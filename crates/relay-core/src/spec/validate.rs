//! Checks a response against the operation it was matched to (concept §7.4 "Enrich").
//!
//! 1. The request is matched ([`Spec::match_request`]); not in spec and ambiguous
//!    matches stop here.
//! 2. The documented response for the status: exact code, `NXX` range, `default`
//!    ([`super::Operation::response_for`]). None is an undocumented status.
//! 3. The content type is compared with the documented media types (parameters
//!    ignored, `image/*` and `*/*` allowed). Only JSON bodies (`application/json`,
//!    `+json`) are validated further.
//! 4. The schema is bundled, translated to plain JSON Schema (`translate.rs`) and
//!    validated with the `jsonschema` crate: Draft 4 for `OpenAPI` 3.0 and Swagger
//!    2.0, 2020-12 for `OpenAPI` 3.1. Formats are asserted, unknown ones ignored.

use jsonschema::error::ValidationErrorKind;
use jsonschema::{Draft, ValidationError};
use serde_json::Value;

use super::check::{Deviation, MatchedOperation, SchemaCheck, SchemaOutcome};
use super::describe::{actual, describe, display_path};
use super::model::{MediaType, Operation, ResponseSpec, Schema, SpecVersion};
use super::translate::{Direction, translate};
use super::validators::Compiled;
use super::{Spec, SpecMatch};

/// Bodies above this size are not parsed for the check; the engine allows up to 100 MiB.
pub const SCHEMA_BODY_LIMIT: usize = 10 * 1024 * 1024;

/// Deviations listed per response; the rest are counted in [`SchemaCheck::more_deviations`].
pub const MAX_DEVIATIONS: usize = 20;

/// Compares a response with what the spec documents for `method` and `url`.
/// `url` is the resolved request URL as sent; `content_type` the response header.
#[must_use]
pub fn check_response(
    spec: &Spec,
    method: &str,
    url: &str,
    status: u16,
    content_type: Option<&str>,
    body: &[u8],
) -> SchemaCheck {
    check_response_redacted(
        spec,
        method,
        url,
        status,
        content_type,
        body,
        &str::to_owned,
    )
}

/// [`check_response`] for output that leaves the process: `redact` runs on every value taken
/// from the body before it is shortened for a deviation, so a secret the body echoes never
/// shows as a cut prefix.
#[must_use]
pub fn check_response_redacted(
    spec: &Spec,
    method: &str,
    url: &str,
    status: u16,
    content_type: Option<&str>,
    body: &[u8],
    redact: &dyn Fn(&str) -> String,
) -> SchemaCheck {
    let operation = match spec.match_request(method, url) {
        SpecMatch::Matched(found) => &spec.operations[found.operation],
        SpecMatch::Ambiguous { .. } => return SchemaCheck::new(SchemaOutcome::Ambiguous),
        SpecMatch::NotInSpec { .. } => return SchemaCheck::new(SchemaOutcome::NotInSpec),
    };
    let base = SchemaCheck {
        operation: Some(matched(operation)),
        ..SchemaCheck::new(SchemaOutcome::Matches)
    };
    let Some(response) = operation.response_for(status) else {
        return SchemaCheck {
            outcome: SchemaOutcome::UndocumentedStatus,
            note: Some(undocumented(operation, status)),
            ..base
        };
    };
    let base = SchemaCheck {
        response: Some(response.status.clone()),
        ..base
    };
    if response.content.is_empty() {
        return SchemaCheck {
            outcome: SchemaOutcome::NoSchema,
            ..base
        };
    }
    let received = content_type.map(essence);
    let Some(media) = media_for(response, received.as_deref()) else {
        return wrong_media_type(base, response, received.as_deref());
    };
    let base = SchemaCheck {
        media_type: Some(media.media_type.clone()),
        schema_name: media.schema.as_ref().and_then(|s| schema_name(spec, s)),
        ..base
    };
    // A wildcard entry (`*/*`, `application/*`) says nothing about the body, the received type does.
    let json = if essence(&media.media_type).ends_with('*') {
        received.as_deref().is_some_and(is_json)
    } else {
        is_json(&media.media_type)
    };
    match &media.schema {
        Some(schema) if json => validate_body(spec, schema, body, base, redact),
        // Other media types are checked by content type only, which passed.
        _ if !json => base,
        None | Some(_) => SchemaCheck {
            outcome: SchemaOutcome::NoSchema,
            ..base
        },
    }
}

fn matched(operation: &Operation) -> MatchedOperation {
    MatchedOperation {
        method: operation.method.clone(),
        path: operation.path.clone(),
        operation_id: operation.operation_id.clone(),
    }
}

fn undocumented(operation: &Operation, status: u16) -> String {
    let documented: Vec<&str> = operation
        .responses
        .iter()
        .map(|r| r.status.as_str())
        .collect();
    format!(
        "status {status} is not documented for {} {} (documented: {})",
        operation.method,
        operation.path,
        documented.join(", ")
    )
}

/// `application/json` from `Application/JSON; charset=utf-8`.
fn essence(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn is_json(media_type: &str) -> bool {
    let media_type = essence(media_type);
    media_type == "application/json" || media_type.ends_with("+json")
}

/// The documented media type for `received`: exact, then `type/*`, then `*/*`. A response
/// without a content type matches when the spec documents only one media type.
fn media_for<'a>(response: &'a ResponseSpec, received: Option<&str>) -> Option<&'a MediaType> {
    let Some(received) = received else {
        return match response.content.as_slice() {
            [only] => Some(only),
            _ => None,
        };
    };
    let main = received.split('/').next().unwrap_or_default();
    let documented = |wanted: &dyn Fn(&str) -> bool| {
        response
            .content
            .iter()
            .find(|media| wanted(&essence(&media.media_type)))
    };
    documented(&|m| m == received)
        .or_else(|| documented(&|m| m.strip_suffix("/*") == Some(main)))
        .or_else(|| documented(&|m| m == "*/*"))
}

fn wrong_media_type(
    base: SchemaCheck,
    response: &ResponseSpec,
    received: Option<&str>,
) -> SchemaCheck {
    let documented: Vec<&str> = response
        .content
        .iter()
        .map(|m| m.media_type.as_str())
        .collect();
    SchemaCheck {
        outcome: SchemaOutcome::Deviates,
        deviations: vec![Deviation {
            path: "body".to_owned(),
            pointer: String::new(),
            keyword: "contentType".to_owned(),
            expected: documented.join(" or "),
            actual: received.unwrap_or("no content type").to_owned(),
        }],
        ..base
    }
}

/// `Book` for a reference to it, `Book[]` for an array of them.
fn schema_name(spec: &Spec, schema: &Schema) -> Option<String> {
    if let Some(name) = schema.ref_name() {
        return Some(name.to_owned());
    }
    let resolved = spec.resolve_schema(schema);
    let items = resolved.value.get("items")?;
    let name = items.get("$ref")?.as_str()?.rsplit('/').next()?;
    (!name.is_empty()).then(|| format!("{name}[]"))
}

fn validate_body(
    spec: &Spec,
    schema: &Schema,
    body: &[u8],
    base: SchemaCheck,
    redact: &dyn Fn(&str) -> String,
) -> SchemaCheck {
    if body.len() > SCHEMA_BODY_LIMIT {
        return SchemaCheck {
            outcome: SchemaOutcome::Skipped,
            note: Some(format!(
                "the body is larger than {} MiB and was not validated",
                SCHEMA_BODY_LIMIT / (1024 * 1024)
            )),
            ..base
        };
    }
    let instance: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(error) => {
            return SchemaCheck {
                outcome: SchemaOutcome::Deviates,
                deviations: vec![Deviation {
                    path: "body".to_owned(),
                    pointer: String::new(),
                    keyword: "json".to_owned(),
                    expected: "JSON".to_owned(),
                    actual: format!("invalid JSON ({error})"),
                }],
                ..base
            };
        }
    };
    match validate(spec, schema, &instance, Direction::Response, redact) {
        Ok(found) => with_deviations(base, found),
        Err(note) => SchemaCheck {
            outcome: SchemaOutcome::Skipped,
            note: Some(note),
            ..base
        },
    }
}

/// What [`validate`] found: deviations, how many more there were, and a note.
pub(crate) struct Found {
    pub deviations: Vec<Deviation>,
    pub more: usize,
    pub note: Option<String>,
}

fn with_deviations(base: SchemaCheck, found: Found) -> SchemaCheck {
    let outcome = if found.deviations.is_empty() {
        SchemaOutcome::Matches
    } else {
        SchemaOutcome::Deviates
    };
    SchemaCheck {
        outcome,
        deviations: found.deviations,
        more_deviations: found.more,
        note: found.note,
        ..base
    }
}

/// Validates `instance` against `schema`; `Err` is a note when the schema cannot be compiled.
/// The compiled validator is cached in `spec` (`validators.rs`).
pub(crate) fn validate(
    spec: &Spec,
    schema: &Schema,
    instance: &Value,
    direction: Direction,
    redact: &dyn Fn(&str) -> String,
) -> Result<Found, String> {
    let entry = spec
        .validators
        .get_or_compile(schema, direction, || compile(spec, schema, direction));
    let compiled = entry.as_ref().as_ref().map_err(Clone::clone)?;
    let deviations: Vec<Deviation> = compiled
        .validator
        .iter_errors(instance)
        .map(|error| deviation(&error, &compiled.schema, instance, redact))
        .collect();
    let mut deviations = unique(deviations);
    let more = deviations.len().saturating_sub(MAX_DEVIATIONS);
    deviations.truncate(MAX_DEVIATIONS);
    let note = (!compiled.unresolved.is_empty()).then(|| {
        format!(
            "not checked, the reference does not resolve: {}",
            compiled.unresolved.join(", ")
        )
    });
    Ok(Found {
        deviations,
        more,
        note,
    })
}

fn compile(spec: &Spec, schema: &Schema, direction: Direction) -> Result<Compiled, String> {
    let bundled = spec.bundle_schema(schema);
    let translated = translate(&bundled, spec.version, direction);
    let draft = match spec.version {
        SpecVersion::OpenApi31 => Draft::Draft202012,
        SpecVersion::OpenApi30 | SpecVersion::Swagger2 => Draft::Draft4,
    };
    let validator = jsonschema::options()
        .with_draft(draft)
        .should_validate_formats(true)
        .build(&translated.schema)
        .map_err(|error| format!("the documented schema cannot be used: {error}"))?;
    Ok(Compiled {
        validator,
        schema: translated.schema,
        unresolved: translated.unresolved,
    })
}

fn deviation(
    error: &ValidationError<'_>,
    schema: &Value,
    instance: &Value,
    redact: &dyn Fn(&str) -> String,
) -> Deviation {
    let pointer = error.instance_path().as_str().to_owned();
    let value = instance.pointer(&pointer).unwrap_or(&Value::Null);
    let keyword = error.kind().keyword().to_owned();
    // The schema object that holds the failing keyword, for describing what was expected.
    let holder = error
        .schema_path()
        .as_str()
        .rsplit_once('/')
        .and_then(|(parent, _)| schema.pointer(parent));
    let (pointer, expected, actual_value) = match error.kind() {
        ValidationErrorKind::Required { property } => {
            let name = property.as_str().unwrap_or_default();
            (
                child(pointer, name),
                "required field".to_owned(),
                "missing".to_owned(),
            )
        }
        ValidationErrorKind::AdditionalProperties { unexpected } => (
            child(pointer, unexpected.first().map_or("", String::as_str)),
            "no further fields".to_owned(),
            format!("field {}", unexpected.join(", ")),
        ),
        ValidationErrorKind::Type { .. } => (
            pointer,
            holder.map_or_else(|| "another type".to_owned(), describe),
            actual(value, redact),
        ),
        ValidationErrorKind::Enum { options } => (pointer, one_of(options), actual(value, redact)),
        ValidationErrorKind::Constant { expected_value } => {
            (pointer, compact(expected_value), actual(value, redact))
        }
        ValidationErrorKind::Format { format } => {
            (pointer, format!("format {format}"), actual(value, redact))
        }
        _ => (pointer, redact(&error.to_string()), actual(value, redact)),
    };
    Deviation {
        path: display_path(instance, &pointer),
        pointer,
        keyword,
        expected,
        actual: actual_value,
    }
}

/// Sorted by place, without repeats (a schema can report the same failure from two branches).
fn unique(mut deviations: Vec<Deviation>) -> Vec<Deviation> {
    fn key(d: &Deviation) -> (&str, &str, &str, &str, &str) {
        (&d.pointer, &d.keyword, &d.expected, &d.actual, &d.path)
    }
    deviations.sort_by(|a, b| key(a).cmp(&key(b)));
    deviations.dedup();
    deviations
}

fn child(mut pointer: String, name: &str) -> String {
    crate::json_pointer::push_segment(&mut pointer, name);
    pointer
}

fn one_of(options: &Value) -> String {
    match options {
        Value::Array(items) => {
            let listed: Vec<String> = items.iter().map(compact).collect();
            format!("one of {}", listed.join(", "))
        }
        other => compact(other),
    }
}

fn compact(value: &Value) -> String {
    let text = value.to_string();
    super::describe::shorten(&text)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::{Deviation, check_response, unique};
    use crate::spec::{SchemaOutcome, Spec, load_bytes};

    const fn shareable<T: Send + Sync>() {}
    // The app keeps the spec, and with it the cache, in state shared across threads.
    const _: () = shareable::<Spec>();

    const SPEC: &str = r##"{
      "openapi": "3.1.0",
      "info": {"title": "Cache", "version": "1"},
      "paths": {
        "/books/{id}": {"get": {"responses": {"200": {"description": "A book",
          "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Book"}}}}}}},
        "/authors/{id}": {"get": {"responses": {"200": {"description": "An author",
          "content": {"application/json": {"schema": {"type": "object", "required": ["name"]}}}}}}}
      },
      "components": {"schemas": {"Book": {"type": "object", "required": ["title"],
        "properties": {"title": {"type": "string"}}}}}
    }"##;

    #[test]
    fn a_second_response_of_an_operation_reuses_the_compiled_validator() {
        let spec = load_bytes(SPEC.as_bytes(), "cache.json").expect("spec");
        let check = |url: &str, body: &str| {
            check_response(
                &spec,
                "GET",
                url,
                200,
                Some("application/json"),
                body.as_bytes(),
            )
            .outcome
        };

        assert_eq!(
            check("/books/1", r#"{"title": "A"}"#),
            SchemaOutcome::Matches
        );
        assert_eq!(
            check("/books/2", r#"{"title": 2}"#),
            SchemaOutcome::Deviates
        );
        assert_eq!(spec.validators.compiled.load(Ordering::Relaxed), 1);

        assert_eq!(check("/authors/1", "{}"), SchemaOutcome::Deviates);
        assert_eq!(spec.validators.compiled.load(Ordering::Relaxed), 2);
    }

    fn at(pointer: &str, keyword: &str) -> Deviation {
        Deviation {
            path: pointer.to_owned(),
            pointer: pointer.to_owned(),
            keyword: keyword.to_owned(),
            expected: String::new(),
            actual: String::new(),
        }
    }

    #[test]
    fn unique_drops_repeats_that_are_not_adjacent() {
        let found = unique(vec![
            at("/a", "type"),
            at("/a", "minimum"),
            at("/a", "type"),
        ]);
        assert_eq!(found, vec![at("/a", "minimum"), at("/a", "type")]);
    }
}
