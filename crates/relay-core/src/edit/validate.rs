//! Rejects values that would turn into other syntax once written into the file: a line break in a
//! one-line field, a header name that reads as a comment, a body line that starts a new block.
//! The re-parse in [`super::apply_edit`] is the final check; these give the precise message.

use super::EditError;

const NON_HTTP_METHODS: &[&str] = &["WEBSOCKET", "GRAPHQL", "GRPC"];

fn invalid(message: impl Into<String>) -> EditError {
    EditError::new("edit.invalid_value", message)
}

/// The text with every closed `{{…}}` removed, so characters inside a variable pass.
fn outside_variables(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((open, close)) = rest
        .find("{{")
        .and_then(|open| Some((open, open + rest[open..].find("}}")?)))
    {
        out.push_str(&rest[..open]);
        rest = &rest[close + 2..];
    }
    out.push_str(rest);
    out
}

pub(super) fn one_line(field: &str, value: &str) -> Result<(), EditError> {
    if value.contains(['\n', '\r']) {
        return Err(invalid(format!("{field} must fit on one line")));
    }
    Ok(())
}

pub(super) fn method(method: &str) -> Result<(), EditError> {
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(invalid("a method is written in capital letters, like POST"));
    }
    if NON_HTTP_METHODS.contains(&method) {
        return Err(invalid(format!("{method} requests are edited in the text")));
    }
    Ok(())
}

pub(super) fn url(url: &str) -> Result<(), EditError> {
    if url.is_empty() {
        return Err(invalid("the URL cannot be empty"));
    }
    one_line("the URL", url)
}

pub(super) fn query_param(name: &str, value: Option<&str>) -> Result<(), EditError> {
    one_line("a query parameter", name)?;
    if outside_variables(name).contains(['=', '&', '#']) {
        return Err(invalid("a parameter name cannot contain =, & or #"));
    }
    if let Some(value) = value {
        one_line("a query value", value)?;
        if outside_variables(value).contains(['&', '#']) {
            return Err(invalid(
                "a query value cannot contain & or #; write them as %26 and %23",
            ));
        }
    }
    Ok(())
}

pub(super) fn header(name: &str, value: &str) -> Result<(), EditError> {
    if name.is_empty() {
        return Err(invalid("a header needs a name"));
    }
    one_line("a header", name)?;
    one_line("a header value", value)?;
    let plain = outside_variables(name);
    let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
    if name.starts_with('#') || !plain.chars().all(token) {
        return Err(invalid(format!("`{name}` is not a valid header name")));
    }
    Ok(())
}

/// No body line may start a new block, a handler, a redirect, a file reference or a response
/// reference (`<> file`, which `JetBrains` reads even though relay keeps it as body text).
pub(super) fn body(text: &str) -> Result<(), EditError> {
    for line in text.lines() {
        let reference = line.strip_prefix('<').is_some_and(|rest| {
            rest.is_empty()
                || rest.starts_with(char::is_whitespace)
                || rest.starts_with("{%")
                || rest.starts_with('>')
        });
        if line.starts_with("###") || line.starts_with('>') || reference {
            return Err(invalid(format!(
                "the body line `{line}` would be read as a separator, handler or file; edit it in the text"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_may_hold_spaces() {
        assert_eq!(outside_variables("a{{ b c }}d{{e"), "ad{{e");
        assert!(query_param("{{ a&b }}", Some("{{ c#d }}")).is_ok());
        assert!(query_param("a", Some("c#d")).is_err());
        assert!(header("X-{{ name }}", "a b").is_ok());
    }

    #[test]
    fn body_refuses_response_references() {
        let error = body("a=1\n<> ./previous.json").unwrap_err();
        assert_eq!(error.kind, "edit.invalid_value");
        assert!(body("<root/>").is_ok());
    }
}
