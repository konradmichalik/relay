use crate::diagnostic::DiagnosticKind;
use crate::span::Spanned;

use super::body::parse_body;
use super::context::Ctx;
use super::handler::{parse_handler, parse_redirect};
use super::lexer::{Block, comment_body, is_blank};
use super::model::{
    Body, Directive, Handler, Header, InPlaceVariable, Protocol, Request, RequestStatus,
    ResponseRedirect, SegmentKind, Url,
};
use super::prelude::{parse_prelude, parse_separator};
use super::request_line::{parse_headers, parse_request_line};

pub(super) struct RequestLine {
    pub method: Spanned<String>,
    pub method_implicit: bool,
    pub url: Url,
    pub http_version: Option<Spanned<String>>,
    pub protocol: Protocol,
}

/// Request parts collected while walking a block.
#[derive(Default)]
pub(super) struct Draft {
    pub title: Option<Spanned<String>>,
    pub name: Option<Spanned<String>>,
    /// Set by lines that only make sense with a request (names, directives,
    /// pre-request handlers), so a block without one is reported.
    pub needs_request: bool,
    pub directives: Vec<Directive>,
    pub pre_request_handlers: Vec<Handler>,
    pub request_line: Option<RequestLine>,
    pub headers: Vec<Header>,
    pub body: Option<Body>,
    pub response_handlers: Vec<Handler>,
    pub response_redirect: Option<ResponseRedirect>,
}

pub(super) fn parse_block(
    ctx: &mut Ctx<'_>,
    block: Block,
    variables: &mut Vec<InPlaceVariable>,
) -> Option<Request> {
    let mark = ctx.diagnostics.len();
    let mut draft = Draft::default();
    if let Some(separator) = block.separator {
        parse_separator(ctx, &mut draft, separator);
    }
    let end = block.end;
    let idx = parse_prelude(ctx, &mut draft, variables, block.first, end);
    if idx == end {
        if draft.needs_request {
            let span = ctx.lines_span(block.start_line(), end - 1);
            ctx.error(
                DiagnosticKind::MissingRequestLine,
                span,
                "request block has no request line",
            );
        }
        return None;
    }
    let idx = parse_request_line(ctx, &mut draft, idx, end);
    let idx = parse_headers(ctx, &mut draft, idx, end);
    let (body, idx) = parse_body(ctx, &draft.headers, idx, end);
    draft.body = body;
    parse_tail(ctx, &mut draft, idx, end);
    let line = draft.request_line.take()?;
    let status = if ctx.errors_since(mark) {
        RequestStatus::Invalid
    } else if line.protocol == Protocol::Http {
        RequestStatus::Ready
    } else {
        RequestStatus::Unsupported
    };
    Some(Request {
        position: 0,
        key: String::new(),
        name: draft.name,
        title: draft.title,
        span: ctx.lines_span(block.start_line(), end - 1),
        method: line.method,
        method_implicit: line.method_implicit,
        url: line.url,
        http_version: line.http_version,
        protocol: line.protocol,
        directives: draft.directives,
        headers: draft.headers,
        body: draft.body,
        pre_request_handlers: draft.pre_request_handlers,
        response_handlers: draft.response_handlers,
        response_redirect: draft.response_redirect,
        status,
    })
}

/// Response handlers, redirects, comments and blank lines after the body.
fn parse_tail(ctx: &mut Ctx<'_>, draft: &mut Draft, start: usize, end: usize) {
    let mut idx = start;
    while idx < end {
        let content = ctx.content(idx);
        if content.starts_with(">>") {
            if let Some(redirect) = parse_redirect(ctx, idx) {
                draft.response_redirect = Some(redirect);
            }
        } else if content.starts_with('>') {
            let (handler, next) = parse_handler(ctx, idx, end, SegmentKind::ResponseHandler);
            draft.response_handlers.extend(handler);
            idx = next;
            continue;
        } else if is_blank(content) {
            ctx.push_segment(SegmentKind::Blank, idx, idx);
        } else if comment_body(content).is_some() {
            ctx.push_segment(SegmentKind::Comment, idx, idx);
        } else {
            ctx.push_segment(SegmentKind::Invalid, idx, idx);
            let span = ctx.span_of(content.trim_end());
            ctx.error(
                DiagnosticKind::UnexpectedLine,
                span,
                "only response handlers and redirects may follow a handler",
            );
        }
        idx += 1;
    }
}
