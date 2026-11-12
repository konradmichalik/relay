use serde::Serialize;

use crate::syntax::{BodyPart, ParsedFile, Protocol, Request, RequestStatus};

use super::query;

/// One request as the form shows it. Values are the raw text of the file, so `{{variables}}`
/// stay visible and nothing is decoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestForm {
    /// 1-based position in the file (`RequestOutline.index`).
    pub position: usize,
    pub key: String,
    /// The `# @name` value, else the `###` title.
    pub name: Option<String>,
    pub method: String,
    /// A short-form request (`https://…` without a method).
    pub method_implicit: bool,
    /// The URL with continuation lines joined, as the parser reads it.
    pub url: String,
    /// The query of `url`, split at `&`.
    pub query: Vec<QueryParam>,
    pub headers: Vec<FormHeader>,
    pub body: FormBody,
    /// Handlers and redirects the form shows but does not edit.
    pub read_only: Vec<ReadOnlyPart>,
    /// False for requests with an error and for protocols relay cannot send; edits are refused.
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QueryParam {
    pub name: String,
    /// `None` for a parameter without `=`.
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FormBody {
    None,
    /// Inline text with `\n` line endings, without leading and trailing blank lines.
    Text {
        text: String,
    },
    /// A body with `< file` parts (multipart uploads); edited in the text only.
    ReadOnly {
        text: String,
        line: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadOnlyKind {
    PreRequestHandler,
    ResponseHandler,
    ResponseRedirect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadOnlyPart {
    pub kind: ReadOnlyKind,
    /// The source text with `\n` line endings.
    pub text: String,
    /// 1-based line where the part starts.
    pub line: usize,
}

/// The form of the request at `position` (1-based), or `None` if the file has no such request.
#[must_use]
pub fn request_form(parsed: &ParsedFile, position: usize) -> Option<RequestForm> {
    let request = parsed.requests.get(position.checked_sub(1)?)?;
    Some(build(parsed, request))
}

pub(super) fn build(parsed: &ParsedFile, request: &Request) -> RequestForm {
    let source = parsed.source.as_str();
    let part = |kind, span: crate::span::Span| ReadOnlyPart {
        kind,
        text: unix(&source[span.range()]),
        line: span.start.line,
    };
    let mut read_only: Vec<ReadOnlyPart> = request
        .pre_request_handlers
        .iter()
        .map(|h| part(ReadOnlyKind::PreRequestHandler, h.span))
        .collect();
    read_only.extend(
        request
            .response_handlers
            .iter()
            .map(|h| part(ReadOnlyKind::ResponseHandler, h.span)),
    );
    read_only.extend(
        request
            .response_redirect
            .iter()
            .map(|r| part(ReadOnlyKind::ResponseRedirect, r.span)),
    );
    read_only.sort_by_key(|p| p.line);
    RequestForm {
        position: request.position,
        key: request.key.clone(),
        name: request
            .name
            .as_ref()
            .or(request.title.as_ref())
            .map(|n| n.value.clone()),
        method: request.method.value.clone(),
        method_implicit: request.method_implicit,
        url: request.url.text.clone(),
        query: query::params(&request.url.text),
        headers: request
            .headers
            .iter()
            .map(|h| FormHeader {
                name: h.name.value.clone(),
                value: h.value.value.clone(),
            })
            .collect(),
        body: body(source, request),
        read_only,
        editable: request.status != RequestStatus::Invalid && request.protocol == Protocol::Http,
    }
}

fn body(source: &str, request: &Request) -> FormBody {
    let Some(body) = &request.body else {
        return FormBody::None;
    };
    match body.parts.as_slice() {
        [BodyPart::Inline { text, .. }] => FormBody::Text { text: unix(text) },
        _ => FormBody::ReadOnly {
            text: unix(&source[body.span.range()]),
            line: body.span.start.line,
        },
    }
}

pub(super) fn unix(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Body text as the parser will read it back: `\n` endings, no blank lines around it.
pub(super) fn normalize_body(text: &str) -> String {
    let text = unix(text);
    let lines: Vec<&str> = text.split('\n').collect();
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let last = lines.iter().rposition(|l| !l.trim().is_empty());
    match (first, last) {
        (Some(first), Some(last)) => lines[first..=last].join("\n"),
        _ => String::new(),
    }
}
