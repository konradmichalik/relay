use crate::diagnostic::DiagnosticKind;

use super::context::Ctx;
use super::model::{Handler, HandlerKind, ResponseRedirect, SegmentKind};

/// Parses `> {% ... %}`, `> file.js` (or the `<` variants) starting at line
/// `idx`. Returns the handler, if well-formed, and the next line to read.
pub(super) fn parse_handler(
    ctx: &mut Ctx<'_>,
    idx: usize,
    end: usize,
    segment: SegmentKind,
) -> (Option<Handler>, usize) {
    let content = ctx.content(idx);
    let rest = content[1..].trim();
    let Some(after_open) = rest.strip_prefix("{%") else {
        ctx.push_segment(segment, idx, idx);
        let handler = file_target(ctx, idx, rest).map(|path| Handler {
            kind: HandlerKind::File { path },
            span: ctx.span_of(content.trim_end()),
        });
        return (handler, idx + 1);
    };
    let start = ctx.offset_of(content);
    let code_start = ctx.offset_of(after_open);
    let Some((last, code_end, close_end)) = find_close(ctx, idx, end, after_open) else {
        ctx.push_segment(segment, idx, end - 1);
        let span = ctx.span(ctx.offset_of(rest), ctx.lines[end - 1].content_end);
        ctx.error(
            DiagnosticKind::UnclosedHandler,
            span,
            "script block is missing its closing `%}`",
        );
        return (None, end);
    };
    ctx.push_segment(segment, idx, last);
    let code = &ctx.text[code_start..code_end];
    let handler = Handler {
        kind: HandlerKind::Script {
            code: ctx.spanned(code),
        },
        span: ctx.span(start, close_end),
    };
    (Some(handler), last + 1)
}

/// Locates `%}`: on the opening line after `{%`, else on a later line.
/// Returns the closing line and the byte offsets of `%}` and just past it.
fn find_close(
    ctx: &Ctx<'_>,
    idx: usize,
    end: usize,
    after_open: &str,
) -> Option<(usize, usize, usize)> {
    if let Some(pos) = after_open.find("%}") {
        let at = ctx.offset_of(after_open) + pos;
        return Some((idx, at, at + 2));
    }
    (idx + 1..end).find_map(|line| {
        let content = ctx.content(line);
        content.find("%}").map(|pos| {
            let at = ctx.offset_of(content) + pos;
            (line, at, at + 2)
        })
    })
}

fn file_target(ctx: &mut Ctx<'_>, idx: usize, path: &str) -> Option<crate::span::Spanned<String>> {
    if path.is_empty() {
        let span = ctx.span_of(ctx.content(idx).trim_end());
        ctx.error(
            DiagnosticKind::MissingPath,
            span,
            "expected a script block `{% ... %}` or a file path",
        );
        return None;
    }
    Some(ctx.spanned(path))
}

/// `>> path` or `>>! path`.
pub(super) fn parse_redirect(ctx: &mut Ctx<'_>, idx: usize) -> Option<ResponseRedirect> {
    let content = ctx.content(idx);
    let (overwrite, rest) = match content.strip_prefix(">>!") {
        Some(rest) => (true, rest),
        None => (false, &content[2..]),
    };
    let path = rest.trim();
    if path.is_empty() {
        ctx.push_segment(SegmentKind::Invalid, idx, idx);
        let span = ctx.span_of(content.trim_end());
        ctx.error(
            DiagnosticKind::MissingPath,
            span,
            "response redirect needs a target path",
        );
        return None;
    }
    ctx.push_segment(SegmentKind::ResponseRedirect, idx, idx);
    let variables = ctx.variables(path);
    Some(ResponseRedirect {
        path: ctx.spanned(path),
        overwrite,
        variables,
        span: ctx.span_of(content.trim_end()),
    })
}
