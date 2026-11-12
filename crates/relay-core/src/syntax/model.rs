use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use crate::diagnostic::{Diagnostic, Severity};
use crate::span::{Span, Spanned};

/// Result of [`parse_file`](super::parse_file). Parsing never fails: problems
/// are reported in `diagnostics` and disable only the affected request.
#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub path: PathBuf,
    pub source: String,
    /// Contiguous, non-overlapping, whole-line slices of `source` in order.
    /// Concatenating their text reproduces `source` byte for byte.
    pub segments: Vec<Segment>,
    pub requests: Vec<Request>,
    pub variables: Vec<InPlaceVariable>,
    pub diagnostics: Vec<Diagnostic>,
}

impl ParsedFile {
    #[must_use]
    pub fn segment_text(&self, segment: &Segment) -> &str {
        &self.source[segment.span.range()]
    }

    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// Every `{{…}}` reference the resolver substitutes: in-place values, URLs, headers,
    /// bodies and `>>` paths.
    pub fn variable_refs(&self) -> impl Iterator<Item = &VariableRef> {
        let in_place = self.variables.iter().flat_map(|var| &var.variables);
        let requests = self.requests.iter().flat_map(|request| {
            let headers = request.headers.iter().flat_map(|h| &h.variables);
            let body = request.body.iter().flat_map(|b| &b.variables);
            let redirect = request.response_redirect.iter().flat_map(|r| &r.variables);
            request
                .url
                .variables
                .iter()
                .chain(headers)
                .chain(body)
                .chain(redirect)
        });
        in_place.chain(requests)
    }

    /// Looks a request up by its unique key (`name`, `name #3` or `#3`).
    #[must_use]
    pub fn request(&self, key: &str) -> Option<&Request> {
        self.requests.iter().find(|r| r.key == key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SegmentKind {
    /// A leading UTF-8 byte order mark.
    ByteOrderMark,
    Separator,
    Blank,
    Comment,
    Directive,
    Name,
    InPlaceVariable,
    RequestLine,
    UrlContinuation,
    Header,
    Body,
    BodyFile,
    PreRequestHandler,
    ResponseHandler,
    ResponseRedirect,
    /// Lines that could not be classified; covered by an error diagnostic.
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Protocol {
    Http,
    WebSocket,
    GraphQl,
    Grpc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RequestStatus {
    Ready,
    /// Parsed, but the protocol cannot be executed yet.
    Unsupported,
    /// The block contains an error diagnostic and must not be sent.
    Invalid,
}

#[derive(Debug, Clone)]
pub struct Request {
    /// 1-based position among the requests of the file.
    pub position: usize,
    /// Unique address inside the file: the name, `name#<n>` for the n-th of
    /// several requests with that name, or `#<position>` for unnamed ones.
    pub key: String,
    pub name: Option<Spanned<String>>,
    pub title: Option<Spanned<String>>,
    /// The whole block, including the `###` separator line.
    pub span: Span,
    pub method: Spanned<String>,
    /// True for short-form requests that consist of the URL only.
    pub method_implicit: bool,
    pub url: Url,
    pub http_version: Option<Spanned<String>>,
    pub protocol: Protocol,
    pub directives: Vec<Directive>,
    pub headers: Vec<Header>,
    pub body: Option<Body>,
    /// `< {% %}` and `< file.js` before the request line, run in order before resolving.
    pub pre_request_handlers: Vec<Handler>,
    pub response_handlers: Vec<Handler>,
    pub response_redirect: Option<ResponseRedirect>,
    pub status: RequestStatus,
}

#[derive(Debug, Clone)]
pub struct Url {
    /// Request line and continuation lines, each trimmed, concatenated.
    pub text: String,
    pub variables: Vec<VariableRef>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectiveKind {
    NoRedirect,
    NoLog,
    NoCookieJar,
    NoAutoEncoding,
    Timeout(Duration),
    ConnectionTimeout(Duration),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    pub kind: DirectiveKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Header {
    pub name: Spanned<String>,
    pub value: Spanned<String>,
    pub variables: Vec<VariableRef>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Body {
    /// From the first to the last non-blank body line, without the final
    /// line break.
    pub span: Span,
    pub parts: Vec<BodyPart>,
    /// Taken from a `multipart/*` `Content-Type` header, if present.
    pub multipart_boundary: Option<String>,
    pub variables: Vec<VariableRef>,
}

#[derive(Debug, Clone)]
pub enum BodyPart {
    Inline {
        text: String,
        span: Span,
    },
    /// `< ./path` line inside the body.
    File {
        path: Spanned<String>,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub struct Handler {
    pub kind: HandlerKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum HandlerKind {
    /// The text between `{%` and `%}`.
    Script {
        code: Spanned<String>,
    },
    File {
        path: Spanned<String>,
    },
}

#[derive(Debug, Clone)]
pub struct ResponseRedirect {
    pub path: Spanned<String>,
    /// `>>!` overwrites, `>>` writes a new file with a suffix.
    pub overwrite: bool,
    pub variables: Vec<VariableRef>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct InPlaceVariable {
    pub name: Spanned<String>,
    pub value: Spanned<String>,
    pub variables: Vec<VariableRef>,
    pub span: Span,
}

/// A `{{...}}` reference. `name` is the trimmed text between the braces;
/// `span` includes the braces. Not resolved by the parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableRef {
    pub name: String,
    pub span: Span,
}
