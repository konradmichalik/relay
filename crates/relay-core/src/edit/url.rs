use std::ops::Range;

use crate::syntax::Request;

use super::lines::{Splice, ends_line, line_start, starts_line, whole_line};

/// One trimmed line of the URL: the request line part or a continuation line.
#[derive(Debug, Clone, Copy)]
struct Piece {
    /// Offset in the joined URL text.
    text: usize,
    /// Offset in the source.
    source: usize,
    len: usize,
}

/// Maps offsets of the joined URL text back to the source, so an edit of the URL changes only
/// the characters it touches and continuation lines keep their layout.
pub(super) struct UrlMap {
    pieces: Vec<Piece>,
    first_line: usize,
}

impl UrlMap {
    /// `None` when the pieces do not join to the parsed URL (then the URL is not edited).
    pub fn new(source: &str, request: &Request) -> Option<Self> {
        let start = request.url.span.start.offset;
        let region = &source[request.url.span.range()];
        let mut pieces = Vec::new();
        let mut text = 0;
        let mut at = start;
        for line in region.split('\n') {
            let trimmed = line.trim_start();
            let lead = line.len() - trimmed.len();
            let piece = trimmed.trim_end();
            if !piece.is_empty() {
                pieces.push(Piece {
                    text,
                    source: at + lead,
                    len: piece.len(),
                });
                text += piece.len();
            }
            at += line.len() + 1;
        }
        let joined: String = pieces
            .iter()
            .map(|p| &source[p.source..p.source + p.len])
            .collect();
        (joined == request.url.text).then(|| Self {
            pieces,
            first_line: line_start(source, start),
        })
    }

    /// Source offset of URL offset `at` as the start of a range: a piece boundary maps to the
    /// start of the later piece.
    fn start(&self, at: usize) -> usize {
        self.pieces
            .iter()
            .find(|p| at < p.text + p.len)
            .or(self.pieces.last())
            .map_or(0, |p| p.source + at.saturating_sub(p.text).min(p.len))
    }

    /// Source offset of URL offset `at` as the end of a range or an insertion point: a piece
    /// boundary maps to the end of the earlier piece.
    fn end(&self, at: usize) -> usize {
        self.pieces
            .iter()
            .find(|p| at <= p.text + p.len)
            .or(self.pieces.last())
            .map_or(0, |p| p.source + at.saturating_sub(p.text).min(p.len))
    }

    /// The source splice for replacing `range` of the URL text with `text`. Deleting whole
    /// continuation lines removes the lines, since a blank one would end the request line.
    pub fn splice(&self, source: &str, range: Range<usize>, text: &str) -> Splice {
        if range.is_empty() {
            return Splice::insert(self.end(range.start), text);
        }
        let start = self.start(range.start);
        let end = self.end(range.end);
        let continuation = line_start(source, start) != self.first_line;
        if text.is_empty() && continuation && starts_line(source, start) && ends_line(source, end) {
            let lines = whole_line(source, start);
            let last = whole_line(source, end);
            return Splice::new(lines.start.min(last.start)..last.end.max(lines.end), "");
        }
        Splice::new(start..end, text)
    }
}

/// The smallest range of `old` to replace to get `new`, on character boundaries.
pub(super) fn diff(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let max_suffix = old.len().min(new.len()) - prefix;
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix) {
        suffix -= 1;
    }
    (prefix..old.len() - suffix, prefix..new.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::diff;

    #[test]
    fn diff_finds_the_changed_middle() {
        assert_eq!(diff("/api/items?x", "/api/books?x"), (5..9, 5..9));
        assert_eq!(diff("a&b", "a"), (1..3, 1..1));
        assert_eq!(diff("aa", "aaa"), (2..2, 2..3));
        assert_eq!(diff("/ä", "/ö"), (1..3, 1..3));
    }
}
