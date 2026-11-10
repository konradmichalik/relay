use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use crate::span::{LineIndex, Span, Spanned};

use super::lexer::Line;
use super::model::{Segment, SegmentKind, VariableRef};

/// Shared parser state. Every `&str` handed to the offset-based helpers must
/// be a sub-slice of `text`; that keeps span arithmetic in one place.
pub(super) struct Ctx<'a> {
    pub text: &'a str,
    pub lines: Vec<Line>,
    index: LineIndex,
    pub segments: Vec<Segment>,
    pub diagnostics: Vec<Diagnostic>,
}

impl<'a> Ctx<'a> {
    pub fn new(text: &'a str, lines: Vec<Line>) -> Self {
        Self {
            text,
            lines,
            index: LineIndex::new(text),
            segments: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    pub fn content(&self, line: usize) -> &'a str {
        let line = self.lines[line];
        &self.text[line.start..line.content_end]
    }

    pub fn offset_of(&self, sub: &str) -> usize {
        let offset = (sub.as_ptr() as usize) - (self.text.as_ptr() as usize);
        debug_assert!(offset + sub.len() <= self.text.len());
        offset
    }

    pub fn span(&self, start: usize, end: usize) -> Span {
        self.index.span(self.text, start, end)
    }

    pub fn span_of(&self, sub: &str) -> Span {
        let start = self.offset_of(sub);
        self.span(start, start + sub.len())
    }

    pub fn spanned(&self, sub: &str) -> Spanned<String> {
        Spanned {
            value: sub.to_owned(),
            span: self.span_of(sub),
        }
    }

    /// Span over whole lines `first..=last`, including the last terminator.
    pub fn lines_span(&self, first: usize, last: usize) -> Span {
        self.span(self.lines[first].start, self.lines[last].end)
    }

    pub fn push_segment(&mut self, kind: SegmentKind, first: usize, last: usize) {
        let span = self.lines_span(first, last);
        self.segments.push(Segment { kind, span });
    }

    pub fn error(&mut self, kind: DiagnosticKind, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(kind, span, message));
    }

    pub fn warning(&mut self, kind: DiagnosticKind, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::warning(kind, span, message));
    }

    pub fn errors_since(&self, mark: usize) -> bool {
        self.diagnostics[mark..]
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    pub fn variables(&mut self, sub: &str) -> Vec<VariableRef> {
        let base = self.offset_of(sub);
        let mut found = Vec::new();
        let mut cursor = 0;
        while let Some(open) = sub[cursor..].find("{{").map(|i| cursor + i) {
            let Some(close) = sub[open + 2..].find("}}").map(|i| open + 2 + i) else {
                let span = self.span(base + open, base + sub.len());
                self.warning(
                    DiagnosticKind::UnclosedVariable,
                    span,
                    "variable reference is missing its closing `}}`",
                );
                break;
            };
            found.push(VariableRef {
                name: sub[open + 2..close].trim().to_owned(),
                span: self.span(base + open, base + close + 2),
            });
            cursor = close + 2;
        }
        found
    }
}
