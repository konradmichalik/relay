use std::collections::HashSet;

use crate::span::Span;
use crate::syntax::{ParsedFile, Request, VariableRef};

/// Which token a reference asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    /// `$auth.token("id")`
    Access,
    /// `$auth.idToken("id")`
    Id,
}

pub(crate) struct AuthReference<'a> {
    pub kind: TokenKind,
    pub id: &'a str,
}

/// Parses `$auth.token("id")` or `$auth.idToken('id')`; `None` for anything else.
pub(crate) fn parse_reference(name: &str) -> Option<AuthReference<'_>> {
    let (kind, rest) = if let Some(rest) = name.strip_prefix("$auth.token(") {
        (TokenKind::Access, rest)
    } else {
        (TokenKind::Id, name.strip_prefix("$auth.idToken(")?)
    };
    let inner = rest.strip_suffix(')')?.trim();
    let id = ['"', '\'']
        .into_iter()
        .find_map(|quote| inner.strip_prefix(quote)?.strip_suffix(quote))?;
    (!id.is_empty()).then_some(AuthReference { kind, id })
}

/// Auth ids `request` refers to in its URL, headers and inline body, also
/// through in-place variables, each with the span of its first reference.
pub(super) fn referenced(file: &ParsedFile, request: &Request) -> Vec<(String, Span)> {
    let mut pending: Vec<&VariableRef> = request
        .url
        .variables
        .iter()
        .chain(request.headers.iter().flat_map(|h| &h.variables))
        .chain(request.body.iter().flat_map(|b| &b.variables))
        .collect();
    let mut visited = HashSet::new();
    let mut found: Vec<(String, Span)> = Vec::new();
    while let Some(reference) = pending.pop() {
        let name = reference.name.trim();
        if let Some(auth) = parse_reference(name) {
            found.push((auth.id.to_owned(), reference.span));
            continue;
        }
        let root = root_name(name);
        if visited.insert(root) {
            let definitions = file.variables.iter().filter(|v| v.name.value == root);
            pending.extend(definitions.flat_map(|v| &v.variables));
        }
    }
    found.sort_by_key(|(_, span)| span.start.offset);
    let mut seen = HashSet::new();
    found.retain(|(id, _)| seen.insert(id.clone()));
    found
}

fn root_name(name: &str) -> &str {
    let name = name.strip_prefix("$.").unwrap_or(name);
    name.find(['.', '[']).map_or(name, |end| &name[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_quote_styles() {
        let access = parse_reference("$auth.token(\"api\")").expect("access");
        assert_eq!((access.kind, access.id), (TokenKind::Access, "api"));
        let id = parse_reference("$auth.idToken( 'a b' )").expect("id");
        assert_eq!((id.kind, id.id), (TokenKind::Id, "a b"));
    }

    #[test]
    fn rejects_other_forms() {
        for name in [
            "$auth.token",
            "$auth.token(api)",
            "$auth.token(\"\")",
            "$auth.token(\"a')",
            "$auth.other(\"a\")",
        ] {
            assert!(parse_reference(name).is_none(), "{name}");
        }
    }
}
