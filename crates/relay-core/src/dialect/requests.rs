//! Request-level signals: GraphQL sent as an ordinary HTTP request.

use super::{Blocks, DialectHint, Found, inside};
use crate::syntax::{BodyPart, ParsedFile, Protocol, Request};

const GRAPHQL_KEYWORDS: &[&str] = &["query", "mutation", "subscription", "fragment", "gql"];

const EQUIVALENT: &str = "Write `GRAPHQL <url>` as the request line (IntelliJ and ijhttp; relay parses it but cannot \
send GraphQL yet), or send a JSON body `{\"query\": \"…\", \"variables\": {…}}`, which all three send alike";

pub(super) fn scan(parsed: &ParsedFile, blocks: &Blocks, found: &mut Found<'_>) {
    let requests = parsed.requests.iter().filter(|request| {
        request.protocol == Protocol::Http && !inside(blocks, request.url.span.start.offset)
    });
    for request in requests {
        if let Some(header) = request.headers.iter().find(|h| {
            h.name.value.eq_ignore_ascii_case("x-request-type")
                && h.value.value.trim().eq_ignore_ascii_case("graphql")
        }) {
            found.push(
                DialectHint::RestClientGraphqlHeader,
                header.span.start.offset,
                header.span.end.offset,
                format!(
                    "VS Code REST Client turns the body into a GraphQL JSON request because of this header; IntelliJ, \
ijhttp and relay send the body as written. {EQUIVALENT}"
                ),
            );
        } else if let Some((start, end)) = graphql_body(parsed, request) {
            found.push(
                DialectHint::HttpYacGraphqlBody,
                start,
                end,
                format!(
                    "httpYac turns a body starting with a GraphQL keyword into a GraphQL JSON request; IntelliJ, ijhttp \
and relay send it as plain text. {EQUIVALENT}"
                ),
            );
        }
    }
}

/// The first body line when it opens a GraphQL document.
fn graphql_body(parsed: &ParsedFile, request: &Request) -> Option<(usize, usize)> {
    let BodyPart::Inline { span, .. } = request.body.as_ref()?.parts.first()? else {
        return None;
    };
    let text = &parsed.source[span.range()];
    let start = span.start.offset + (text.len() - text.trim_start().len());
    let line = parsed.source[start..span.end.offset].lines().next()?;
    let word = line
        .split(|c: char| c.is_whitespace() || c == '{' || c == '(')
        .next()?;
    GRAPHQL_KEYWORDS
        .contains(&word)
        .then(|| (start, start + line.trim_end().len()))
}
