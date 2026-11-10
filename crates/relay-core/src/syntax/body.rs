use crate::diagnostic::DiagnosticKind;
use crate::span::Span;

use super::context::Ctx;
use super::lexer::{is_blank, is_left_reference};
use super::model::{Body, BodyPart, Header, SegmentKind};

/// Parses the body from `start` up to the first handler line (`>`) or the end
/// of the block. Returns the body, if any, and the index of the handler line.
pub(super) fn parse_body(
    ctx: &mut Ctx<'_>,
    headers: &[Header],
    start: usize,
    end: usize,
) -> (Option<Body>, usize) {
    let stop = (start..end)
        .find(|&idx| ctx.content(idx).starts_with('>'))
        .unwrap_or(end);
    let first = (start..stop).find(|&idx| !is_blank(ctx.content(idx)));
    let last = (start..stop).rev().find(|&idx| !is_blank(ctx.content(idx)));
    let (Some(first), Some(last)) = (first, last) else {
        push_blanks(ctx, start, stop);
        return (None, stop);
    };
    push_blanks(ctx, start, first);
    let mut body = Body {
        span: ctx.span(ctx.lines[first].start, ctx.lines[last].content_end),
        parts: Vec::new(),
        multipart_boundary: multipart_boundary(headers),
        variables: Vec::new(),
    };
    let mut run_start = None;
    for idx in first..=last {
        if is_left_reference(ctx.content(idx)) {
            if let Some(run) = run_start.take() {
                push_inline(ctx, &mut body, run, idx - 1);
            }
            push_file(ctx, &mut body, idx);
        } else if run_start.is_none() {
            run_start = Some(idx);
        }
    }
    if let Some(run) = run_start {
        push_inline(ctx, &mut body, run, last);
    }
    push_blanks(ctx, last + 1, stop);
    (Some(body), stop)
}

fn push_blanks(ctx: &mut Ctx<'_>, start: usize, stop: usize) {
    for idx in start..stop {
        ctx.push_segment(SegmentKind::Blank, idx, idx);
    }
}

fn push_inline(ctx: &mut Ctx<'_>, body: &mut Body, first: usize, last: usize) {
    ctx.push_segment(SegmentKind::Body, first, last);
    let text = &ctx.text[ctx.lines[first].start..ctx.lines[last].content_end];
    body.variables.extend(ctx.variables(text));
    body.parts.push(BodyPart::Inline {
        text: text.to_owned(),
        span: ctx.span_of(text),
    });
}

fn push_file(ctx: &mut Ctx<'_>, body: &mut Body, idx: usize) {
    ctx.push_segment(SegmentKind::BodyFile, idx, idx);
    let content = ctx.content(idx);
    let path = content[1..].trim();
    if path.is_empty() {
        let span: Span = ctx.span_of(content.trim_end());
        ctx.error(
            DiagnosticKind::MissingPath,
            span,
            "body file reference `<` needs a path",
        );
        return;
    }
    body.variables.extend(ctx.variables(path));
    body.parts.push(BodyPart::File {
        path: ctx.spanned(path),
        span: ctx.span_of(content.trim_end()),
    });
}

fn multipart_boundary(headers: &[Header]) -> Option<String> {
    let header = headers
        .iter()
        .find(|h| h.name.value.eq_ignore_ascii_case("content-type"))?;
    let value = &header.value.value;
    if !value.to_ascii_lowercase().starts_with("multipart/") {
        return None;
    }
    value.split(';').skip(1).find_map(|param| {
        let (key, raw) = param.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case("boundary")
            .then(|| raw.trim().trim_matches('"').to_owned())
    })
}
