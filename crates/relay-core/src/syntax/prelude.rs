use std::time::Duration;

use crate::diagnostic::DiagnosticKind;

use super::block::Draft;
use super::context::Ctx;
use super::handler::parse_handler;
use super::lexer::{comment_body, is_blank, is_left_reference};
use super::model::{Directive, DirectiveKind, InPlaceVariable, SegmentKind};

/// Consumes the lines before the request line and returns the index of the
/// request line, or `end` if the block has none.
pub(super) fn parse_prelude(
    ctx: &mut Ctx<'_>,
    draft: &mut Draft,
    variables: &mut Vec<InPlaceVariable>,
    start: usize,
    end: usize,
) -> usize {
    let mut idx = start;
    while idx < end {
        let content = ctx.content(idx);
        if is_blank(content) {
            ctx.push_segment(SegmentKind::Blank, idx, idx);
        } else if let Some(comment) = comment_body(content) {
            parse_comment(ctx, draft, idx, comment);
        } else if content.starts_with('@') {
            parse_variable(ctx, variables, idx, content);
        } else if is_left_reference(content) {
            let (handler, next) = parse_handler(ctx, idx, end, SegmentKind::PreRequestHandler);
            if let Some(handler) = handler {
                // ijhttp 2025.2 silently skips a request with two of them; relay runs them in order.
                if !draft.pre_request_handlers.is_empty() {
                    ctx.warning(
                        DiagnosticKind::MultiplePreRequestHandlers,
                        handler.span,
                        "relay runs every pre-request handler in order, but ijhttp skips a request with more than one",
                    );
                }
                draft.pre_request_handlers.push(handler);
            }
            draft.needs_request = true;
            idx = next;
            continue;
        } else {
            return idx;
        }
        idx += 1;
    }
    end
}

pub(super) fn parse_separator(ctx: &mut Ctx<'_>, draft: &mut Draft, idx: usize) {
    ctx.push_segment(SegmentKind::Separator, idx, idx);
    let title = ctx.content(idx)[3..].trim();
    if !title.is_empty() {
        draft.title = Some(ctx.spanned(title));
    }
}

fn parse_comment(ctx: &mut Ctx<'_>, draft: &mut Draft, idx: usize, comment: &str) {
    let tag = comment.trim();
    let Some(tag) = tag.strip_prefix('@') else {
        ctx.push_segment(SegmentKind::Comment, idx, idx);
        return;
    };
    let word_end = tag
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(tag.len());
    let (word, rest) = tag.split_at(word_end);
    let kind = match word {
        "name" => return parse_name(ctx, draft, idx, rest),
        "no-redirect" => DirectiveKind::NoRedirect,
        "no-log" => DirectiveKind::NoLog,
        "no-cookie-jar" => DirectiveKind::NoCookieJar,
        "no-auto-encoding" => DirectiveKind::NoAutoEncoding,
        "timeout" | "connection-timeout" => {
            let Some(duration) = parse_duration(ctx, rest.trim(), tag) else {
                ctx.push_segment(SegmentKind::Directive, idx, idx);
                draft.needs_request = true;
                return;
            };
            if word == "timeout" {
                DirectiveKind::Timeout(duration)
            } else {
                DirectiveKind::ConnectionTimeout(duration)
            }
        }
        _ => {
            ctx.push_segment(SegmentKind::Comment, idx, idx);
            return;
        }
    };
    ctx.push_segment(SegmentKind::Directive, idx, idx);
    draft.needs_request = true;
    draft.directives.push(Directive {
        kind,
        span: ctx.span_of(tag),
    });
}

fn parse_name(ctx: &mut Ctx<'_>, draft: &mut Draft, idx: usize, rest: &str) {
    let rest = rest.trim_start();
    let value = rest.strip_prefix('=').unwrap_or(rest).trim();
    if value.is_empty() {
        ctx.push_segment(SegmentKind::Comment, idx, idx);
        let span = ctx.span_of(ctx.content(idx).trim());
        ctx.warning(
            DiagnosticKind::InvalidName,
            span,
            "`@name` without a name is ignored",
        );
        return;
    }
    ctx.push_segment(SegmentKind::Name, idx, idx);
    draft.needs_request = true;
    draft.name = Some(ctx.spanned(value));
}

/// Seconds without a unit, otherwise `ms`, `s` or `m`.
fn parse_duration(ctx: &mut Ctx<'_>, value: &str, tag: &str) -> Option<Duration> {
    let (digits, unit) = value
        .find(|c: char| !c.is_ascii_digit())
        .map_or((value, ""), |i| value.split_at(i));
    let amount = digits.parse::<u64>().ok();
    let duration = match (amount, unit) {
        (Some(n), "" | "s") => Some(Duration::from_secs(n)),
        (Some(n), "ms") => Some(Duration::from_millis(n)),
        (Some(n), "m") => n.checked_mul(60).map(Duration::from_secs),
        _ => None,
    };
    if duration.is_none() {
        let span = ctx.span_of(tag);
        ctx.error(
            DiagnosticKind::InvalidDirectiveValue,
            span,
            format!("`{value}` is not a duration; use seconds or a value with `ms`, `s` or `m`"),
        );
    }
    duration
}

fn parse_variable(
    ctx: &mut Ctx<'_>,
    variables: &mut Vec<InPlaceVariable>,
    idx: usize,
    content: &str,
) {
    let line = content.trim_end();
    let declaration = &line[1..];
    let parsed = declaration.split_once('=').and_then(|(name, value)| {
        let name = name.trim();
        let valid = !name.is_empty() && !name.contains(char::is_whitespace);
        valid.then(|| (name, value.trim()))
    });
    let Some((name, value)) = parsed else {
        ctx.push_segment(SegmentKind::Invalid, idx, idx);
        let span = ctx.span_of(line);
        ctx.error(
            DiagnosticKind::InvalidVariable,
            span,
            "in-place variables need the form `@name = value`",
        );
        return;
    };
    ctx.push_segment(SegmentKind::InPlaceVariable, idx, idx);
    let refs = ctx.variables(value);
    variables.push(InPlaceVariable {
        name: ctx.spanned(name),
        value: ctx.spanned(value),
        variables: refs,
        span: ctx.span_of(line),
    });
}
