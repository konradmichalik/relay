//! "Insert schema check as client.test" (concept §7.4 "Generate").
//!
//! The check is plain JavaScript of the `JetBrains` handler API (`client.test`,
//! `client.assert`, `response.status`, `response.body`), ES5 only, so it runs in
//! `IntelliJ`, `ijhttp` and relay alike. It checks the status and the required
//! keys of the documented body, nothing deeper: a portable snapshot of the
//! spec, not a second validator. relay writes no annotation of its own.

use std::fmt::Write as _;

use serde_json::Value;

use super::Spec;
use super::translate::{Direction, translate};
use crate::edit::lines::{eol_of, with_eol};
use crate::syntax::{HandlerKind, ParsedFile, Request};

/// Text to insert at a byte offset of the `.http` source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub offset: usize,
    pub insert: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertError {
    /// The request's response handler is a file (`> checks/book.js`); the check belongs there.
    HandlerFile(String),
}

impl std::fmt::Display for InsertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HandlerFile(path) => write!(
                f,
                "the response handler is the file {path}; add the check there"
            ),
        }
    }
}

impl std::error::Error for InsertError {}

/// The `client.test` for `status` of operation `operation` ([`Spec::operations`]), indented
/// for a `> {% %}` block; `None` when the operation does not document `status`.
#[must_use]
pub fn client_test_script(spec: &Spec, operation: usize, status: u16) -> Option<String> {
    let op = spec.operations.get(operation)?;
    let response = op.response_for(status)?;
    let media = response.content.iter().find(|media| {
        let media = media.media_type.to_ascii_lowercase();
        media.starts_with("application/json") || media.contains("+json")
    });
    let shape = media.and_then(|media| media.schema.as_ref()).map(|schema| {
        let bundled = spec.bundle_schema(schema);
        let translated = translate(&bundled, spec.version, Direction::Response).schema;
        Shape::of(&translated, &translated)
    });
    let name = media
        .and_then(|media| media.schema.as_ref())
        .and_then(|schema| schema.ref_name().map(str::to_owned));
    let label = [
        Some(format!(
            "{} {} returns {}",
            op.method, op.path, response.status
        )),
        name,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let mut js = String::new();
    let _ = writeln!(js, "    client.test({}, function () {{", quoted(&label));
    let _ = writeln!(js, "        {}", status_assert(&response.status, status));
    match shape {
        Some(Shape::Object(keys)) => {
            js.push_str("        var body = response.body;\n");
            js.push_str("        client.assert(body !== null && typeof body === \"object\" && !Array.isArray(body), \"Expected a JSON object\");\n");
            write_keys(&mut js, &keys, "body", "        ");
        }
        Some(Shape::Array(keys)) => {
            js.push_str("        var body = response.body;\n");
            js.push_str("        client.assert(Array.isArray(body), \"Expected a JSON array\");\n");
            if !keys.is_empty() {
                js.push_str("        body.forEach(function (item) {\n");
                write_keys(&mut js, &keys, "item", "            ");
                js.push_str("        });\n");
            }
        }
        Some(Shape::Other) | None => {}
    }
    js.push_str("    });\n");
    Some(js)
}

fn status_assert(documented: &str, received: u16) -> String {
    let bytes = documented.as_bytes();
    let is_range = bytes.len() == 3 && bytes[1..].eq_ignore_ascii_case(b"XX");
    if is_range && let Some(class) = char::from(bytes[0]).to_digit(10) {
        let low = class * 100;
        return format!(
            "client.assert(response.status >= {low} && response.status < {}, \"Expected status {documented}, got \" + response.status);",
            low + 100
        );
    }
    // `default` documents whatever came back; the received status stands in for it.
    let code = documented.parse::<u16>().unwrap_or(received);
    format!(
        "client.assert(response.status === {code}, \"Expected status {code}, got \" + response.status);"
    )
}

fn write_keys(js: &mut String, keys: &[String], target: &str, indent: &str) {
    if keys.is_empty() {
        return;
    }
    let list: Vec<String> = keys.iter().map(|key| quoted(key)).collect();
    let _ = writeln!(
        js,
        "{indent}[{}].forEach(function (key) {{",
        list.join(", ")
    );
    let _ = writeln!(
        js,
        "{indent}    client.assert(Object.prototype.hasOwnProperty.call({target}, key), \"Missing required key \" + key);"
    );
    let _ = writeln!(js, "{indent}}});");
}

fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// The top level of a body schema, as far as the generated check looks.
enum Shape {
    Object(Vec<String>),
    Array(Vec<String>),
    Other,
}

impl Shape {
    fn of(schema: &Value, root: &Value) -> Self {
        let schema = follow(schema, root);
        let kind = schema.get("type").and_then(Value::as_str);
        if kind == Some("array") || (kind.is_none() && schema.get("items").is_some()) {
            let items = schema.get("items").map(|items| follow(items, root));
            return Self::Array(items.map(|items| required(items, root)).unwrap_or_default());
        }
        if kind == Some("object")
            || schema.get("properties").is_some()
            || schema.get("allOf").is_some()
        {
            return Self::Object(required(schema, root));
        }
        Self::Other
    }
}

/// `required` of the schema and of its `allOf` members, in order, without duplicates.
fn required(schema: &Value, root: &Value) -> Vec<String> {
    let schema = follow(schema, root);
    let own = schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned);
    let inherited = schema
        .get("allOf")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|member| required(member, root));
    let mut keys: Vec<String> = Vec::new();
    for key in own.chain(inherited) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// A `#/$defs/…` reference of the bundle, followed a few steps.
fn follow<'v>(schema: &'v Value, root: &'v Value) -> &'v Value {
    let mut current = schema;
    for _ in 0..8 {
        let next = current
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix('#'))
            .and_then(|pointer| root.pointer(pointer));
        match next {
            Some(next) => current = next,
            None => break,
        }
    }
    // A Draft 4 bundle wraps a root reference in `allOf` next to `$defs`.
    match current
        .get("allOf")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([only]) if current.get("$defs").is_some() && current.get("type").is_none() => {
            follow(only, root)
        }
        _ => current,
    }
}

/// Where `script` (from [`client_test_script`]) goes in `request`: before the `%}` of its inline
/// response handler, or as a new `> {% %}` block after the body.
///
/// # Errors
///
/// [`InsertError::HandlerFile`] when the response handler is a file.
pub fn insert_response_check(
    parsed: &ParsedFile,
    request: &Request,
    script: &str,
) -> Result<TextEdit, InsertError> {
    let inline = request
        .response_handlers
        .iter()
        .find_map(|handler| match &handler.kind {
            HandlerKind::Script { code } => Some(code.span.end.offset),
            HandlerKind::File { .. } => None,
        });
    let eol = eol_of(&parsed.source, request);
    if let Some(offset) = inline {
        let before = parsed.source[..offset].chars().next_back();
        let insert = if before == Some('\n') {
            with_eol(script, eol)
        } else {
            with_eol(&format!("\n{script}"), eol)
        };
        return Ok(TextEdit { offset, insert });
    }
    if let Some(HandlerKind::File { path }) = request.response_handlers.first().map(|h| &h.kind) {
        return Err(InsertError::HandlerFile(path.value.clone()));
    }
    let offset = [
        Some(request.url.span.end.offset),
        request.headers.last().map(|header| header.span.end.offset),
        request.body.as_ref().map(|body| body.span.end.offset),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(request.span.end.offset);
    Ok(TextEdit {
        offset,
        insert: with_eol(&format!("\n\n> {{%\n{script}%}}"), eol),
    })
}
