//! Plain words for schemas, values and paths in deviations (`user.groups: expected
//! array<string>, got string "admin"`).

use std::fmt::Write as _;

use serde_json::Value;

/// Longest value preview; longer ones are cut with `…`.
const PREVIEW: usize = 40;

/// What a schema expects: `string`, `array<string>`, `Book`, `string or null`.
pub(crate) fn describe(schema: &Value) -> String {
    describe_depth(schema, 0)
}

fn describe_depth(schema: &Value, depth: usize) -> String {
    if depth > 3 {
        return "value".to_owned();
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return reference.rsplit('/').next().unwrap_or(reference).to_owned();
    }
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::String(kind)) => vec![kind.as_str()],
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if types.is_empty() {
        return "value".to_owned();
    }
    let words: Vec<String> = types
        .iter()
        .map(|kind| match (*kind, schema.get("items")) {
            ("array", Some(items)) if items.is_object() => {
                format!("array<{}>", describe_depth(items, depth + 1))
            }
            (kind, _) => kind.to_owned(),
        })
        .collect();
    words.join(" or ")
}

/// The JSON type of a value plus a short preview: `string "admin"`, `integer 42`, `object`.
/// `redact` runs on a string before it is cut, so a secret that straddles the cut is not left
/// as a prefix nobody can match any more.
pub(crate) fn actual(value: &Value, redact: &dyn Fn(&str) -> String) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => format!("boolean {flag}"),
        Value::Number(number) if number.is_i64() || number.is_u64() => format!("integer {number}"),
        Value::Number(number) => format!("number {number}"),
        Value::String(text) => format!(
            "string {}",
            shorten(&Value::String(redact(text)).to_string())
        ),
        Value::Array(items) => format!("array of {}", items.len()),
        Value::Object(_) => "object".to_owned(),
    }
}

pub(crate) fn shorten(text: &str) -> String {
    if text.chars().count() <= PREVIEW {
        return text.to_owned();
    }
    let cut: String = text.chars().take(PREVIEW).collect();
    format!("{cut}…")
}

/// `user.groups[0]` for `/user/groups/0`; `body` for the body itself. The instance decides
/// whether a numeric segment is an array index or an object key.
pub(crate) fn display_path(instance: &Value, pointer: &str) -> String {
    if pointer.is_empty() {
        return "body".to_owned();
    }
    let mut out = String::new();
    let mut current = Some(instance);
    for raw in pointer.split('/').skip(1) {
        let segment = raw.replace("~1", "/").replace("~0", "~");
        let is_index = matches!(current, Some(Value::Array(_)));
        current = current.and_then(|value| match value {
            Value::Array(items) => segment.parse::<usize>().ok().and_then(|i| items.get(i)),
            Value::Object(map) => map.get(&segment),
            _ => None,
        });
        if is_index {
            let _ = write!(out, "[{segment}]");
        } else if is_identifier(&segment) {
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(&segment);
        } else {
            let _ = write!(out, "[{}]", Value::String(segment));
        }
    }
    out
}

fn is_identifier(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '$')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn paths_use_dots_and_brackets() {
        let body = json!({ "user": { "groups": ["a"], "a b": 1 }, "200": [] });
        assert_eq!(display_path(&body, ""), "body");
        assert_eq!(display_path(&body, "/user/groups/0"), "user.groups[0]");
        assert_eq!(display_path(&body, "/user/a b"), "user[\"a b\"]");
        assert_eq!(display_path(&json!([{ "id": 1 }]), "/0/id"), "[0].id");
    }

    #[test]
    fn long_strings_are_cut() {
        let long = "x".repeat(60);
        assert_eq!(
            actual(&json!(long), &str::to_owned).chars().count(),
            "string ".len() + PREVIEW + 1
        );
    }
}
