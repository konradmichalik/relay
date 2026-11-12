//! Turns a bundled spec schema into plain JSON Schema for the validator.
//!
//! `OpenAPI` 3.1 is JSON Schema 2020-12 already. `OpenAPI` 3.0 and Swagger 2.0 use
//! an extended Draft 4 subset; what they add is rewritten here, schema objects
//! only (never inside `properties` names, `enum`, `example` or `default`):
//!
//! | Written | Becomes |
//! |---|---|
//! | `nullable: true` (3.0), `x-nullable: true` (Swagger) | `null` added to `type` (and `enum`); without `type`, `anyOf: [schema, {type: null}]` |
//! | `type: file` (Swagger) | no type constraint |
//! | `x-…` keys, `discriminator`, `xml`, `externalDocs`, `example` | dropped; `oneOf`/`anyOf` are validated as written |
//!
//! For every version, `readOnly` properties are not required in a request body
//! and `writeOnly` properties are not required in a response, as `OpenAPI`
//! defines. A `$ref` the bundle could not resolve accepts anything and is named
//! in the notes, so one broken reference does not disable the whole check.

use serde_json::{Map, Value};

use super::model::SpecVersion;

/// Which side of the exchange a schema describes; decides the `readOnly`/`writeOnly` rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Request,
    Response,
}

/// The validator input and what was given up on the way.
pub(crate) struct Translated {
    pub schema: Value,
    /// References that resolve nowhere, as written.
    pub unresolved: Vec<String>,
}

/// Keywords whose value is one schema.
const SCHEMA_KEYWORDS: &[&str] = &[
    "items",
    "additionalItems",
    "additionalProperties",
    "not",
    "contains",
    "propertyNames",
    "if",
    "then",
    "else",
    "unevaluatedItems",
    "unevaluatedProperties",
    "contentSchema",
];

/// Keywords whose value is a list of schemas.
const LIST_KEYWORDS: &[&str] = &["allOf", "anyOf", "oneOf", "prefixItems", "items"];

/// Keywords whose value maps names to schemas.
const MAP_KEYWORDS: &[&str] = &[
    "properties",
    "patternProperties",
    "$defs",
    "definitions",
    "dependentSchemas",
];

/// Annotations of the `OpenAPI` dialect that no validator understands.
const DROPPED: &[&str] = &["discriminator", "xml", "externalDocs", "example"];

pub(crate) fn translate(schema: &Value, version: SpecVersion, direction: Direction) -> Translated {
    let mut walker = Walker {
        root: schema,
        version,
        direction,
        unresolved: Vec::new(),
    };
    let schema = walker.schema(schema);
    Translated {
        schema,
        unresolved: walker.unresolved,
    }
}

struct Walker<'a> {
    /// The bundle, for following `#/$defs/…` when a property's flags are needed.
    root: &'a Value,
    version: SpecVersion,
    direction: Direction,
    unresolved: Vec<String>,
}

impl Walker<'_> {
    fn schema(&mut self, value: &Value) -> Value {
        let Value::Object(map) = value else {
            return value.clone();
        };
        if let Some(Value::String(reference)) = map.get("$ref")
            && !is_local(reference)
        {
            if !self.unresolved.contains(reference) {
                self.unresolved.push(reference.clone());
            }
            return Value::Object(Map::new());
        }
        let mut out = Map::new();
        for (key, item) in map {
            if self.dropped(key) {
                continue;
            }
            let item = match key.as_str() {
                "required" => self.required(map, item),
                k if MAP_KEYWORDS.contains(&k) => self.map(item),
                k if LIST_KEYWORDS.contains(&k) && item.is_array() => self.list(item),
                k if SCHEMA_KEYWORDS.contains(&k) => self.schema(item),
                "type" if self.legacy() && item == "file" => continue,
                _ => item.clone(),
            };
            out.insert(key.clone(), item);
        }
        if self.nullable(map) {
            return nullable(out);
        }
        Value::Object(out)
    }

    fn legacy(&self) -> bool {
        self.version != SpecVersion::OpenApi31
    }

    fn dropped(&self, key: &str) -> bool {
        if !self.legacy() {
            return false;
        }
        key.starts_with("x-") || key == "nullable" || DROPPED.contains(&key)
    }

    fn nullable(&self, map: &Map<String, Value>) -> bool {
        let flag = match self.version {
            SpecVersion::OpenApi30 => "nullable",
            SpecVersion::Swagger2 => "x-nullable",
            SpecVersion::OpenApi31 => return false,
        };
        map.get(flag).and_then(Value::as_bool) == Some(true)
    }

    fn map(&mut self, value: &Value) -> Value {
        match value {
            Value::Object(entries) => Value::Object(
                entries
                    .iter()
                    .map(|(name, item)| (name.clone(), self.schema(item)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn list(&mut self, value: &Value) -> Value {
        match value {
            Value::Array(items) => {
                Value::Array(items.iter().map(|item| self.schema(item)).collect())
            }
            other => other.clone(),
        }
    }

    /// `required` without the properties this direction never carries.
    fn required(&self, map: &Map<String, Value>, value: &Value) -> Value {
        let Value::Array(names) = value else {
            return value.clone();
        };
        let skipped = match self.direction {
            Direction::Request => "readOnly",
            Direction::Response => "writeOnly",
        };
        let properties = map.get("properties").and_then(Value::as_object);
        let kept = names
            .iter()
            .filter(|name| {
                let property = name
                    .as_str()
                    .and_then(|name| properties?.get(name))
                    .map(|schema| self.follow(schema));
                property
                    .and_then(|p| p.get(skipped))
                    .and_then(Value::as_bool)
                    != Some(true)
            })
            .cloned()
            .collect();
        Value::Array(kept)
    }

    /// One `#/$defs/…` step, enough for a property that is a reference.
    fn follow<'v>(&'v self, schema: &'v Value) -> &'v Value {
        schema
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix('#'))
            .and_then(|pointer| self.root.pointer(pointer))
            .unwrap_or(schema)
    }
}

/// The bundle rewrites every resolvable reference to `#/$defs/…`; anything else points nowhere.
fn is_local(reference: &str) -> bool {
    reference.starts_with("#/$defs/") || reference == "#"
}

fn nullable(mut map: Map<String, Value>) -> Value {
    match map.get("type").cloned() {
        Some(Value::String(kind)) => {
            map.insert(
                "type".into(),
                Value::Array(vec![kind.into(), "null".into()]),
            );
        }
        Some(Value::Array(mut kinds)) => {
            if !kinds.iter().any(|k| k == "null") {
                kinds.push("null".into());
            }
            map.insert("type".into(), Value::Array(kinds));
        }
        _ => {
            return serde_json::json!({ "anyOf": [Value::Object(map), { "type": "null" }] });
        }
    }
    if let Some(Value::Array(options)) = map.get_mut("enum")
        && !options.iter().any(Value::is_null)
    {
        options.push(Value::Null);
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn response(schema: &Value, version: SpecVersion) -> Value {
        translate(schema, version, Direction::Response).schema
    }

    #[test]
    fn nullable_in_3_0_adds_null_to_the_type_and_enum() {
        let schema = json!({ "type": "string", "nullable": true, "enum": ["a"] });
        assert_eq!(
            response(&schema, SpecVersion::OpenApi30),
            json!({ "type": ["string", "null"], "enum": ["a", null] })
        );
    }

    #[test]
    fn nullable_without_a_type_wraps_the_schema() {
        let schema = json!({ "allOf": [{ "$ref": "#/$defs/Book" }], "nullable": true });
        assert_eq!(
            response(&schema, SpecVersion::OpenApi30),
            json!({ "anyOf": [{ "allOf": [{ "$ref": "#/$defs/Book" }] }, { "type": "null" }] })
        );
    }

    #[test]
    fn nullable_is_only_a_keyword_in_3_0() {
        let schema = json!({ "type": "string", "nullable": true });
        assert_eq!(response(&schema, SpecVersion::OpenApi31), schema);
    }

    #[test]
    fn swagger_uses_x_nullable_and_type_file() {
        let schema = json!({
            "type": "object",
            "properties": {
                "image": { "type": "file" },
                "note": { "type": "string", "x-nullable": true, "x-order": 2 }
            }
        });
        assert_eq!(
            response(&schema, SpecVersion::Swagger2),
            json!({
                "type": "object",
                "properties": { "image": {}, "note": { "type": ["string", "null"] } }
            })
        );
    }

    #[test]
    fn property_names_that_look_like_keywords_stay() {
        let schema = json!({
            "type": "object",
            "properties": { "x-total": { "type": "integer" }, "nullable": { "type": "boolean" } },
            "example": { "x-total": 1 }
        });
        assert_eq!(
            response(&schema, SpecVersion::OpenApi30),
            json!({
                "type": "object",
                "properties": { "x-total": { "type": "integer" }, "nullable": { "type": "boolean" } }
            })
        );
    }

    #[test]
    fn read_and_write_only_properties_leave_required_by_direction() {
        let schema = json!({
            "type": "object",
            "required": ["id", "password", "name"],
            "properties": {
                "id": { "$ref": "#/$defs/Id" },
                "password": { "type": "string", "writeOnly": true },
                "name": { "type": "string" }
            },
            "$defs": { "Id": { "type": "string", "readOnly": true } }
        });
        let required = |direction| {
            translate(&schema, SpecVersion::OpenApi31, direction).schema["required"].clone()
        };
        assert_eq!(required(Direction::Response), json!(["id", "name"]));
        assert_eq!(required(Direction::Request), json!(["password", "name"]));
    }

    #[test]
    fn unresolved_references_accept_anything_and_are_named() {
        let schema = json!({ "type": "array", "items": { "$ref": "#/components/schemas/Gone" } });
        let translated = translate(&schema, SpecVersion::OpenApi31, Direction::Response);
        assert_eq!(translated.schema, json!({ "type": "array", "items": {} }));
        assert_eq!(translated.unresolved, ["#/components/schemas/Gone"]);
    }
}
