//! Picks one request of a parsed file, as `relay send` and the app's Send do.

use std::fmt::Write as _;

use crate::syntax::{ParsedFile, Request};

/// How a target names a request inside its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    /// `login`, `login#2`, `#3`, a position `3`, or a name used once.
    Key(String),
    /// A line inside the request's block.
    Line(usize),
    /// No key: the file must contain exactly one request.
    Only,
}

/// Why no single request was selected; `kind` is a stable `usage.*` code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectError {
    pub kind: &'static str,
    /// Includes the candidate list, one `key (line n)` per line.
    pub message: String,
}

impl std::fmt::Display for SelectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SelectError {}

/// The request `selector` names in `parsed`.
pub fn select<'a>(parsed: &'a ParsedFile, selector: &Selector) -> Result<&'a Request, SelectError> {
    let requests = &parsed.requests;
    match selector {
        Selector::Only => match requests.as_slice() {
            [] => Err(SelectError {
                kind: "usage.no_requests",
                message: "no requests found".to_owned(),
            }),
            [only] => Ok(only),
            _ => Err(ambiguous("the file has several requests", requests.iter())),
        },
        Selector::Line(line) => requests
            .iter()
            .rfind(|r| r.span.start.line <= *line && *line <= r.span.end.line)
            .ok_or_else(|| unknown(&format!("no request at line {line}"), parsed)),
        Selector::Key(key) => select_key(parsed, key),
    }
}

/// Exact key first (`login`, `login#2`, `#3`), then a position (`3`), then a duplicated name.
fn select_key<'a>(parsed: &'a ParsedFile, key: &str) -> Result<&'a Request, SelectError> {
    if let Some(request) = parsed.request(key) {
        return Ok(request);
    }
    if let Ok(position) = key.trim_start_matches('#').parse::<usize>()
        && let Some(request) = parsed.requests.iter().find(|r| r.position == position)
    {
        return Ok(request);
    }
    let named: Vec<_> = parsed
        .requests
        .iter()
        .filter(|r| display_name(r) == Some(key))
        .collect();
    if named.is_empty() {
        Err(unknown(&format!("no request `{key}`"), parsed))
    } else {
        Err(ambiguous(
            &format!("several requests are named `{key}`"),
            named.into_iter(),
        ))
    }
}

fn display_name(request: &Request) -> Option<&str> {
    request
        .name
        .as_ref()
        .or(request.title.as_ref())
        .map(|n| n.value.as_str())
}

fn unknown(message: &str, parsed: &ParsedFile) -> SelectError {
    SelectError {
        kind: "usage.unknown_request",
        message: format!("{message}; {}", candidates(parsed.requests.iter())),
    }
}

fn ambiguous<'a>(message: &str, requests: impl Iterator<Item = &'a Request>) -> SelectError {
    SelectError {
        kind: "usage.ambiguous_request",
        message: format!("{message}; {}", candidates(requests)),
    }
}

fn candidates<'a>(requests: impl Iterator<Item = &'a Request>) -> String {
    let mut text = String::from("candidates:");
    for request in requests {
        let _ = write!(
            text,
            "\n  {} (line {})",
            request.key, request.span.start.line
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::syntax::parse_file;

    #[test]
    fn keys_select_by_name_position_or_report_candidates() {
        let parsed = parse_file(
            Path::new("api.http"),
            "### a\nGET http://h/1\n\n###\nGET http://h/2\n\n### a\nGET http://h/3\n",
        );

        let key = |k: &str| select(&parsed, &Selector::Key(k.to_owned())).map(|r| r.position);
        assert_eq!(key("a#2"), Ok(3));
        assert_eq!(key("#2"), Ok(2));
        assert_eq!(key("2"), Ok(2));
        assert_eq!(key("a").map_err(|e| e.kind), Err("usage.ambiguous_request"));
        assert_eq!(key("b").map_err(|e| e.kind), Err("usage.unknown_request"));
        assert_eq!(
            select(&parsed, &Selector::Line(5)).map(|r| r.position),
            Ok(2)
        );
    }
}
