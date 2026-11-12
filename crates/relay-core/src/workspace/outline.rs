use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::diagnostic::Severity;
use crate::dialect::{Dialect, Explained, analyze, explain};
use crate::syntax::{Request, RequestStatus, parse_file};

/// What the sidebar and the editor gutter show for one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOutline {
    pub path: PathBuf,
    pub request_count: usize,
    pub diagnostic_count: usize,
    pub requests: Vec<RequestOutline>,
    /// Parse diagnostics and dialect hints, in source order, for editor markers. A hint on the
    /// span of a parse diagnostic is folded into that diagnostic's message instead.
    pub diagnostics: Vec<OutlineDiagnostic>,
    /// The tool the file appears to be written for; hints explain the lines that do not port.
    pub dialect: Dialect,
}

/// A parse diagnostic in the shape the editor needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineDiagnostic {
    /// Stable code such as `parse.header_missing_colon`.
    pub kind: &'static str,
    pub message: String,
    /// 1-based line where the diagnostic starts.
    pub line: usize,
    pub span: ByteSpan,
    pub severity: OutlineSeverity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OutlineSeverity {
    Error,
    Warning,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestOutline {
    /// 1-based position in the file.
    pub index: usize,
    /// Unique address inside the file (`name`, `name#2` or `#3`).
    pub key: String,
    /// `# @name`, else the `###` title.
    pub name: Option<String>,
    pub method: String,
    /// Request line and continuation lines, unresolved.
    pub url: String,
    /// 1-based line of the request line.
    pub line: usize,
    /// The whole block, including its `###` separator.
    pub span: ByteSpan,
    pub status: RequestStatus,
}

/// A half-open byte range `[start, end)` in the file's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

/// Outlines `text` as the content of `path`.
#[must_use]
pub fn outline(path: &Path, text: &str) -> FileOutline {
    let parsed = parse_file(path, text);
    let requests: Vec<_> = parsed.requests.iter().map(request_outline).collect();
    let report = analyze(&parsed);
    let diagnostics = explain(parsed.diagnostics.clone(), report.hints);
    FileOutline {
        path: path.to_path_buf(),
        request_count: requests.len(),
        diagnostic_count: diagnostics.len(),
        requests,
        diagnostics: diagnostics.iter().map(outline_diagnostic).collect(),
        dialect: report.dialect,
    }
}

fn outline_diagnostic(explained: &Explained) -> OutlineDiagnostic {
    let diagnostic = &explained.diagnostic;
    OutlineDiagnostic {
        kind: diagnostic.kind.code(),
        message: explained.full_message(),
        line: diagnostic.span.start.line,
        span: ByteSpan {
            start: diagnostic.span.start.offset,
            end: diagnostic.span.end.offset,
        },
        severity: match diagnostic.severity {
            Severity::Error => OutlineSeverity::Error,
            Severity::Warning => OutlineSeverity::Warning,
            Severity::Hint => OutlineSeverity::Hint,
        },
    }
}

/// Reads `path` and outlines it.
pub fn read_outline(path: &Path) -> std::io::Result<FileOutline> {
    let text = std::fs::read_to_string(path)?;
    Ok(outline(path, &text))
}

fn request_outline(request: &Request) -> RequestOutline {
    RequestOutline {
        index: request.position,
        key: request.key.clone(),
        name: request
            .name
            .as_ref()
            .or(request.title.as_ref())
            .map(|name| name.value.clone()),
        method: request.method.value.clone(),
        url: request.url.text.clone(),
        line: request.url.span.start.line,
        span: ByteSpan {
            start: request.span.start.offset,
            end: request.span.end.offset,
        },
        status: request.status,
    }
}
