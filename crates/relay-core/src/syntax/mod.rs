//! Parser for `.http` and `.rest` files in the `IntelliJ` HTTP Client dialect.
//!
//! The parser is line-based and lossless: [`ParsedFile::segments`] tile the
//! source, so tooling can map every byte back to a construct.

mod block;
mod body;
mod context;
mod handler;
mod lexer;
mod model;
mod naming;
mod prelude;
mod request_line;

use std::path::Path;

pub use model::{
    Body, BodyPart, Directive, DirectiveKind, Handler, HandlerKind, Header, InPlaceVariable,
    ParsedFile, Protocol, Request, RequestStatus, ResponseRedirect, Segment, SegmentKind, Url,
    VariableRef,
};

/// Parses one file. Never fails: syntax errors become diagnostics and only
/// disable the request block they occur in.
#[must_use]
pub fn parse_file(path: &Path, text: &str) -> ParsedFile {
    let lines = lexer::split_lines(text);
    let blocks = lexer::split_blocks(text, &lines);
    let mut ctx = context::Ctx::new(text, lines);
    let bom = lexer::bom_len(text);
    if bom > 0 {
        let span = ctx.span(0, bom);
        ctx.segments.push(Segment {
            kind: SegmentKind::ByteOrderMark,
            span,
        });
    }
    let mut variables = Vec::new();
    let mut requests: Vec<Request> = blocks
        .into_iter()
        .filter_map(|block| block::parse_block(&mut ctx, block, &mut variables))
        .collect();
    naming::assign_keys(&mut requests);
    ParsedFile {
        path: path.to_path_buf(),
        source: text.to_owned(),
        segments: ctx.segments,
        requests,
        variables,
        diagnostics: ctx.diagnostics,
    }
}
