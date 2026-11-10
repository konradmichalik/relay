use crate::diagnostic::DiagnosticKind;
use crate::span::{Span, Spanned};

use super::block::{Draft, RequestLine};
use super::context::Ctx;
use super::lexer::{comment_body, is_blank, is_continuation};
use super::model::{Header, Protocol, SegmentKind, Url};

const KNOWN_METHODS: &[&str] = &[
    "GET",
    "POST",
    "PUT",
    "PATCH",
    "DELETE",
    "HEAD",
    "OPTIONS",
    "TRACE",
    "CONNECT",
    "WEBSOCKET",
    "GRAPHQL",
    "GRPC",
];

/// Parses the request line at `idx` plus indented URL continuation lines and
/// returns the index of the first line after them.
pub(super) fn parse_request_line(
    ctx: &mut Ctx<'_>,
    draft: &mut Draft,
    idx: usize,
    end: usize,
) -> usize {
    ctx.push_segment(SegmentKind::RequestLine, idx, idx);
    let line = ctx.content(idx).trim();
    let first = line.split_whitespace().next().unwrap_or(line);
    let has_more = first.len() < line.len();
    let explicit = is_method_token(first) && (has_more || KNOWN_METHODS.contains(&first));
    let (method, url_start) = if explicit {
        (ctx.spanned(first), line[first.len()..].trim_start())
    } else {
        let at = ctx.span_of(&line[..0]);
        let method = Spanned {
            value: "GET".to_owned(),
            span: at,
        };
        (method, line)
    };

    let mut pieces = vec![url_start];
    let mut next = idx + 1;
    while next < end && is_continuation(ctx.content(next)) {
        ctx.push_segment(SegmentKind::UrlContinuation, next, next);
        pieces.push(ctx.content(next).trim());
        next += 1;
    }
    let http_version = split_version(ctx, &mut pieces);
    let url = build_url(ctx, &pieces);
    if url.text.is_empty() {
        let span = ctx.span_of(line);
        ctx.error(DiagnosticKind::MissingUrl, span, "request line has no URL");
    }
    let protocol = protocol_of(&method.value);
    if protocol != Protocol::Http {
        ctx.warning(
            DiagnosticKind::UnsupportedProtocol,
            method.span,
            format!("{} requests are not supported yet", method.value),
        );
    }
    draft.request_line = Some(RequestLine {
        method,
        method_implicit: !explicit,
        url,
        http_version,
        protocol,
    });
    next
}

fn is_method_token(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_uppercase())
}

fn protocol_of(method: &str) -> Protocol {
    match method {
        "WEBSOCKET" => Protocol::WebSocket,
        "GRAPHQL" => Protocol::GraphQl,
        "GRPC" => Protocol::Grpc,
        _ => Protocol::Http,
    }
}

/// Removes a trailing `HTTP/x` token from the last URL piece.
fn split_version(ctx: &Ctx<'_>, pieces: &mut Vec<&str>) -> Option<Spanned<String>> {
    let last = *pieces.last()?;
    let token = last.split_whitespace().last()?;
    let alone = token.len() == last.len();
    if !token.starts_with("HTTP/") || (alone && pieces.len() == 1) {
        return None;
    }
    let remaining = last[..last.len() - token.len()].trim_end();
    if remaining.is_empty() {
        pieces.pop();
    } else if let Some(slot) = pieces.last_mut() {
        *slot = remaining;
    }
    Some(ctx.spanned(token))
}

/// `raw` is never empty: it always holds the URL part of the request line.
fn build_url(ctx: &mut Ctx<'_>, raw: &[&str]) -> Url {
    let pieces: Vec<&str> = raw.iter().copied().filter(|p| !p.is_empty()).collect();
    let text = pieces.concat();
    let variables = pieces.iter().flat_map(|p| ctx.variables(p)).collect();
    let span = match (pieces.first(), pieces.last()) {
        (Some(first), Some(last)) => Span {
            start: ctx.span_of(first).start,
            end: ctx.span_of(last).end,
        },
        _ => raw
            .first()
            .map_or_else(|| ctx.span(0, 0), |piece| ctx.span_of(piece)),
    };
    Url {
        text,
        variables,
        span,
    }
}

/// Parses header lines until the blank line before the body or a handler
/// line. Returns the index of that line (the blank line is consumed).
pub(super) fn parse_headers(
    ctx: &mut Ctx<'_>,
    draft: &mut Draft,
    start: usize,
    end: usize,
) -> usize {
    let mut idx = start;
    while idx < end {
        let content = ctx.content(idx);
        if is_blank(content) {
            ctx.push_segment(SegmentKind::Blank, idx, idx);
            return idx + 1;
        }
        if content.starts_with('>') {
            return idx;
        }
        if comment_body(content).is_some() {
            ctx.push_segment(SegmentKind::Comment, idx, idx);
        } else if let Some(header) = parse_header(ctx, content) {
            ctx.push_segment(SegmentKind::Header, idx, idx);
            draft.headers.push(header);
        } else {
            ctx.push_segment(SegmentKind::Invalid, idx, idx);
            let span = ctx.span_of(content.trim_end());
            ctx.error(
                DiagnosticKind::HeaderMissingColon,
                span,
                "header lines need the form `Name: value`",
            );
        }
        idx += 1;
    }
    end
}

fn parse_header(ctx: &mut Ctx<'_>, content: &str) -> Option<Header> {
    let line = content.trim();
    let (name, value) = line.split_once(':')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let value = value.trim();
    let variables = ctx.variables(value);
    Some(Header {
        name: ctx.spanned(name),
        value: ctx.spanned(value),
        variables,
        span: ctx.span_of(line),
    })
}
