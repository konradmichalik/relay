use crate::span::Span;
use crate::syntax::VariableRef;

/// A `{{…}}` occurrence in a text, found the same way the parser finds them.
pub(super) struct Occurrence {
    pub start: usize,
    pub end: usize,
    pub name: String,
}

pub(super) fn scan(text: &str) -> Vec<Occurrence> {
    let mut found = Vec::new();
    let mut cursor = 0;
    while let Some(open) = text[cursor..].find("{{").map(|i| cursor + i) {
        let Some(close) = text[open + 2..].find("}}").map(|i| open + 2 + i) else {
            break;
        };
        found.push(Occurrence {
            start: open,
            end: close + 2,
            name: text[open + 2..close].trim().to_owned(),
        });
        cursor = close + 2;
    }
    found
}

/// Source spans for the occurrences of `text`: the parser's spans when they
/// line up one to one, otherwise `fallback` for each.
pub(super) fn spans(
    occurrences: &[Occurrence],
    refs: &[&VariableRef],
    fallback: Span,
) -> Vec<Span> {
    if refs.len() == occurrences.len() {
        refs.iter().map(|r| r.span).collect()
    } else {
        vec![fallback; occurrences.len()]
    }
}

/// The parser's references whose spans lie inside `span`.
pub(super) fn refs_within(refs: &[VariableRef], span: Span) -> Vec<&VariableRef> {
    refs.iter()
        .filter(|r| {
            r.span.start.offset >= span.start.offset && r.span.end.offset <= span.end.offset
        })
        .collect()
}

/// Rebuilds `text` with each occurrence replaced by `replace(index)`;
/// `None` keeps the occurrence as written.
pub(super) fn substitute(
    text: &str,
    occurrences: &[Occurrence],
    mut replace: impl FnMut(usize) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (idx, occ) in occurrences.iter().enumerate() {
        out.push_str(&text[cursor..occ.start]);
        match replace(idx) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&text[occ.start..occ.end]),
        }
        cursor = occ.end;
    }
    out.push_str(&text[cursor..]);
    out
}
