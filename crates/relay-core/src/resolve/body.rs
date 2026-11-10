//! Request bodies: inline text and `< file` parts, joined without separators as `ijhttp` does.
//!
//! `multipart/form-data` bodies are re-encoded the way `ijhttp` 2025.2 sends them: CRLF between
//! the structural lines, part headers lowercased and reduced to `content-disposition` (`name`
//! and `filename` only; a part without a name gets its 0-based index), `content-length` and
//! `content-type` (`*/*` when missing, plus `; charset=UTF-8` for parts without a `filename`),
//! and `content-transfer-encoding: binary` for parts with a `filename`. Blank lines before a
//! part's content and trailing whitespace after it are dropped; line breaks inside the content
//! stay as written and file bytes are sent unchanged. Unlike `ijhttp`, which replaces the
//! boundary with a random one, the boundary from the `Content-Type` header is kept; the
//! preamble is dropped (`ijhttp` sends only the preamble then). Other `multipart/*` bodies are
//! sent as written.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::paths::{PathError, trusted_path};
use crate::span::Span;
use crate::syntax::{Body, BodyPart};

use super::{Missing, Resolver, template};

/// A body part after substitution: text, or the bytes of a `< file` line.
enum Segment {
    Text(String),
    File(Vec<u8>),
}

pub(super) fn build(resolver: &mut Resolver<'_>, base: &Path, body: &Body) -> Vec<u8> {
    let segments = segments(resolver, base, body);
    if let Some(boundary) = &body.multipart_boundary {
        let lines = lines(&segments);
        let parts = split_parts(&lines, boundary);
        if parts.iter().any(Part::is_form_data) {
            return encode_form(&parts, boundary);
        }
    }
    let mut out = Vec::new();
    for segment in &segments {
        match segment {
            Segment::Text(text) => out.extend_from_slice(text.as_bytes()),
            Segment::File(bytes) => out.extend_from_slice(bytes),
        }
    }
    out
}

fn segments(resolver: &mut Resolver<'_>, base: &Path, body: &Body) -> Vec<Segment> {
    let mut segments = Vec::new();
    for part in &body.parts {
        match part {
            BodyPart::Inline { text, span } => {
                let refs = template::refs_within(&body.variables, *span);
                let text = resolver.substitute(text, &refs, *span, Missing::Error);
                segments.push(Segment::Text(text));
            }
            BodyPart::File { path, span } => {
                let refs = template::refs_within(&body.variables, path.span);
                let path = resolver.substitute(&path.value, &refs, path.span, Missing::Error);
                if let Some(bytes) = file_part(resolver, base, &path, *span) {
                    segments.push(Segment::File(bytes));
                }
            }
        }
    }
    segments
}

/// Every inline part starts and ends on a line boundary, so a file is one opaque line.
enum Line<'a> {
    Text(&'a str),
    File(&'a [u8]),
}

impl Line<'_> {
    fn is_blank(&self) -> bool {
        matches!(self, Line::Text(text) if text.trim().is_empty())
    }
}

fn lines(segments: &[Segment]) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    for segment in segments {
        match segment {
            Segment::Text(text) => lines.extend(
                text.split('\n')
                    .map(|line| Line::Text(line.strip_suffix('\r').unwrap_or(line))),
            ),
            Segment::File(bytes) => lines.push(Line::File(bytes)),
        }
    }
    lines
}

struct Part<'a> {
    headers: Vec<(&'a str, &'a str)>,
    content: &'a [Line<'a>],
}

impl Part<'_> {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(given, _)| given.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    }

    fn is_form_data(&self) -> bool {
        self.header("content-disposition").is_some_and(|value| {
            value
                .trim_start()
                .get(..9)
                .is_some_and(|kind| kind.eq_ignore_ascii_case("form-data"))
        })
    }
}

/// Parts between `--boundary` lines; the preamble and anything after `--boundary--` are dropped.
fn split_parts<'a>(lines: &'a [Line<'a>], boundary: &str) -> Vec<Part<'a>> {
    let delimiter = format!("--{boundary}");
    let close = format!("{delimiter}--");
    let mut parts = Vec::new();
    let mut start: Option<usize> = None;
    for (index, line) in lines.iter().enumerate() {
        let Line::Text(text) = line else { continue };
        let text = text.trim_end();
        if text != delimiter && text != close {
            continue;
        }
        if let Some(first) = start {
            parts.push(part(&lines[first..index]));
        }
        if text == close {
            return parts;
        }
        start = Some(index + 1);
    }
    if let Some(first) = start {
        parts.push(part(&lines[first..]));
    }
    parts
}

fn part<'a>(lines: &'a [Line<'a>]) -> Part<'a> {
    let mut headers = Vec::new();
    let mut index = 0;
    while let Some(Line::Text(text)) = lines.get(index) {
        index += 1;
        if text.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = text.split_once(':') {
            headers.push((name.trim(), value.trim()));
        }
    }
    let mut content = &lines[index.min(lines.len())..];
    while content.first().is_some_and(Line::is_blank) {
        content = &content[1..];
    }
    while content.last().is_some_and(Line::is_blank) {
        content = &content[..content.len() - 1];
    }
    Part { headers, content }
}

/// Text lines are joined with `\n`; a file joins its neighbours without a separator.
fn content_bytes(lines: &[Line<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let previous_is_text = index > 0 && matches!(lines[index - 1], Line::Text(_));
        match line {
            Line::Text(text) => {
                if previous_is_text {
                    out.push(b'\n');
                }
                let text = if index + 1 == lines.len() {
                    text.trim_end()
                } else {
                    text
                };
                out.extend_from_slice(text.as_bytes());
            }
            Line::File(bytes) => out.extend_from_slice(bytes),
        }
    }
    out
}

fn encode_form(parts: &[Part<'_>], boundary: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let disposition = part.header("content-disposition").unwrap_or_default();
        let name = disposition_param(disposition, "name").unwrap_or_else(|| index.to_string());
        let filename = disposition_param(disposition, "filename");
        let content = content_bytes(part.content);
        let mut content_type = part.header("content-type").unwrap_or("*/*").to_owned();
        let has_charset = content_type
            .split(';')
            .skip(1)
            .any(|param| param.trim().to_ascii_lowercase().starts_with("charset="));
        if filename.is_none() && !has_charset {
            content_type.push_str("; charset=UTF-8");
        }

        let filename_param = filename
            .as_ref()
            .map(|filename| format!("; filename=\"{filename}\""))
            .unwrap_or_default();
        let encoding = if filename.is_some() {
            "content-transfer-encoding: binary\r\n"
        } else {
            ""
        };
        let head = format!(
            "--{boundary}\r\ncontent-disposition: form-data; name=\"{name}\"{filename_param}\r\n\
             content-length: {}\r\ncontent-type: {content_type}\r\n{encoding}\r\n",
            content.len()
        );
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(&content);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// A `name=value` or `name="value"` parameter of a `Content-Disposition` value.
fn disposition_param(value: &str, name: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|param| {
        let (key, raw) = param.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| raw.trim().trim_matches('"').to_owned())
    })
}

/// File contents with variables substituted; undefined names stay as
/// written. Non-UTF-8 files are sent unchanged.
fn file_part(resolver: &mut Resolver<'_>, base: &Path, path: &str, span: Span) -> Option<Vec<u8>> {
    let bytes = match read_trusted(resolver, &base.join(path), span) {
        Ok(bytes) => bytes,
        Err(diagnostic) => {
            resolver.errors.push(diagnostic);
            return None;
        }
    };
    match String::from_utf8(bytes) {
        Ok(text) => Some(
            resolver
                .substitute(&text, &[], span, Missing::Keep)
                .into_bytes(),
        ),
        Err(err) => Some(err.into_bytes()),
    }
}

fn read_trusted(resolver: &Resolver<'_>, path: &Path, span: Span) -> Result<Vec<u8>, Diagnostic> {
    let trust = &resolver.ctx.trust;
    let canonical = trusted_path(path, &trust.workspace_root, trust.allow_outside_workspace)
        .map_err(|err| match err {
            PathError::Missing(err) => io_error(&err, path, span),
            PathError::OutsideWorkspace => Diagnostic::error(
                DiagnosticKind::PathOutsideWorkspace,
                span,
                format!(
                    "{} is outside the workspace; allow it with `--allow-outside-workspace`",
                    path.display()
                ),
            ),
        })?;
    fs::read(&canonical).map_err(|err| io_error(&err, path, span))
}

fn io_error(err: &std::io::Error, path: &Path, span: Span) -> Diagnostic {
    if err.kind() == ErrorKind::NotFound {
        let message = format!("body file {} does not exist", path.display());
        return Diagnostic::error(DiagnosticKind::MissingFile, span, message);
    }
    let message = format!("cannot read body file {}: {err}", path.display());
    Diagnostic::error(DiagnosticKind::UnreadableFile, span, message)
}
