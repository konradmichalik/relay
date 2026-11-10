/// One physical line. `content_end` excludes the `\n` or `\r\n` terminator,
/// `end` includes it, so consecutive lines tile the source without gaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Line {
    pub start: usize,
    pub content_end: usize,
    pub end: usize,
}

/// Byte length of a leading UTF-8 byte order mark, which no line includes.
pub(super) fn bom_len(text: &str) -> usize {
    if text.starts_with('\u{FEFF}') {
        '\u{FEFF}'.len_utf8()
    } else {
        0
    }
}

pub(super) fn split_lines(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut start = bom_len(text);
    for (newline, _) in text.match_indices('\n') {
        let content_end = if text[start..newline].ends_with('\r') {
            newline - 1
        } else {
            newline
        };
        lines.push(Line {
            start,
            content_end,
            end: newline + 1,
        });
        start = newline + 1;
    }
    if start < text.len() {
        lines.push(Line {
            start,
            content_end: text.len(),
            end: text.len(),
        });
    }
    lines
}

/// A request block: an optional `###` separator line followed by the lines
/// up to the next separator. Indices refer to the line list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Block {
    pub separator: Option<usize>,
    pub first: usize,
    pub end: usize,
}

impl Block {
    pub fn start_line(&self) -> usize {
        self.separator.unwrap_or(self.first)
    }
}

pub(super) fn split_blocks(text: &str, lines: &[Line]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut current = Block {
        separator: None,
        first: 0,
        end: 0,
    };
    for (idx, line) in lines.iter().enumerate() {
        if is_separator(&text[line.start..line.content_end]) {
            push_non_empty(&mut blocks, current, idx);
            current = Block {
                separator: Some(idx),
                first: idx + 1,
                end: idx + 1,
            };
        }
    }
    push_non_empty(&mut blocks, current, lines.len());
    blocks
}

fn push_non_empty(blocks: &mut Vec<Block>, block: Block, end: usize) {
    let block = Block { end, ..block };
    if block.separator.is_some() || block.first < block.end {
        blocks.push(block);
    }
}

pub(super) fn is_separator(content: &str) -> bool {
    content.starts_with("###")
}

pub(super) fn is_blank(content: &str) -> bool {
    content.trim().is_empty()
}

/// Text after the comment marker (`#` or `//`), or `None` for other lines.
pub(super) fn comment_body(content: &str) -> Option<&str> {
    let trimmed = content.trim_start();
    if let Some(rest) = trimmed.strip_prefix("//") {
        Some(rest)
    } else if trimmed.starts_with('#') {
        Some(trimmed.trim_start_matches('#'))
    } else {
        None
    }
}

/// `< ./file` or `< {% ... %}`. A bare `<` followed by a non-space, such as
/// `<root>`, is XML body text, not a reference.
pub(super) fn is_left_reference(content: &str) -> bool {
    content.strip_prefix('<').is_some_and(|rest| {
        rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with("{%")
    })
}

pub(super) fn is_continuation(content: &str) -> bool {
    content.starts_with([' ', '\t']) && !is_blank(content)
}
