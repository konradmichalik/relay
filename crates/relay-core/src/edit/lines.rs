use std::ops::Range;

use crate::syntax::Request;

/// Replaces `range` of the source with `text`. Splices of one edit never overlap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Splice {
    pub range: Range<usize>,
    pub text: String,
}

impl Splice {
    pub fn new(range: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
        }
    }

    pub fn insert(at: usize, text: impl Into<String>) -> Self {
        Self::new(at..at, text)
    }
}

pub(super) fn apply(source: &str, mut splices: Vec<Splice>) -> String {
    splices.sort_by_key(|s| (s.range.start, s.range.end));
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for splice in splices {
        out.push_str(&source[at..splice.range.start]);
        out.push_str(&splice.text);
        at = splice.range.end;
    }
    out.push_str(&source[at..]);
    out
}

/// The line ending of the request's block, else of the file, else `\n`.
pub(crate) fn eol_of(source: &str, request: &Request) -> &'static str {
    let probe = |text: &str| {
        text.find('\n').map(|at| {
            if text[..at].ends_with('\r') {
                "\r\n"
            } else {
                "\n"
            }
        })
    };
    probe(&source[request.span.range()])
        .or_else(|| probe(source))
        .unwrap_or("\n")
}

/// Start of the line holding `offset`; the first line starts after a byte order mark.
pub(super) fn line_start(source: &str, offset: usize) -> usize {
    source[..offset].rfind('\n').map_or_else(
        || {
            if source.starts_with('\u{FEFF}') {
                '\u{FEFF}'.len_utf8()
            } else {
                0
            }
        },
        |at| at + 1,
    )
}

/// End of the line holding `offset`, after its terminator (or the end of the text).
pub(super) fn line_end(source: &str, offset: usize) -> usize {
    source[offset..]
        .find('\n')
        .map_or(source.len(), |at| offset + at + 1)
}

/// End of the line content holding `offset`, before `\r\n` or `\n`.
pub(super) fn content_end(source: &str, offset: usize) -> usize {
    let end = line_end(source, offset);
    let line = &source[offset..end];
    offset + line.trim_end_matches('\n').trim_end_matches('\r').len()
}

/// The whole line holding `offset`. A last line without terminator takes the line break before
/// it along instead, so the line above keeps ending where the file ends.
pub(super) fn whole_line(source: &str, offset: usize) -> Range<usize> {
    let start = line_start(source, offset);
    let end = line_end(source, offset);
    if source[start..end].ends_with('\n') || start == 0 {
        return start..end;
    }
    let previous = content_end(source, line_start(source, start - 1));
    previous..end
}

/// Whether only spaces and tabs lie between the line start and `offset`.
pub(super) fn starts_line(source: &str, offset: usize) -> bool {
    source[line_start(source, offset)..offset]
        .chars()
        .all(|c| c == ' ' || c == '\t')
}

/// Whether only spaces and tabs lie between `offset` and the line's terminator.
pub(super) fn ends_line(source: &str, offset: usize) -> bool {
    source[offset..content_end(source, offset)]
        .chars()
        .all(|c| c == ' ' || c == '\t')
}

pub(super) fn is_blank_line(source: &str, offset: usize) -> bool {
    source[offset..content_end(source, offset)]
        .trim()
        .is_empty()
}

/// Turns any line endings into `eol`.
pub(crate) fn with_eol(text: &str, eol: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', eol)
}
