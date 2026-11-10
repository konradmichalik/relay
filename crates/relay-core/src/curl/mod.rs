//! cURL import (`relay import curl`) and export (`relay send --as-curl`), concept §11.2.
//!
//! [`parse_curl`] reads a command as a POSIX shell would split it (single and
//! double quotes, `$'…'`, backslash escapes and line continuations) and takes
//! over the flags that describe the request. A [`CurlRequest`] holds what curl
//! would send, including the headers curl adds on its own (`Content-Type` for
//! `-d` and `--json`). Flags without an equivalent in a `.http` request are
//! skipped and reported in [`CurlRequest::notes`]; unknown flags too, so the
//! import never fails on them.
//!
//! [`to_http`] renders one request block; `-u` becomes the
//! `Authorization: Basic user password` shorthand and `-F` a multipart body
//! with the boundary `WebAppBoundary`. [`to_curl`] goes the other way for a
//! resolved request. For the supported subset, curl → `.http` → curl → `.http`
//! yields the same `.http` text.

mod emit;
mod parse;
mod shell;

use std::fmt;

pub use emit::{to_curl, to_http};
pub use parse::parse_curl;
pub use shell::split_words;

/// A request as curl would send it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurlRequest {
    pub method: String,
    pub url: String,
    /// In command order, then the headers curl derives from the body flags.
    pub headers: Vec<(String, String)>,
    pub basic_auth: Option<BasicAuth>,
    pub body: Option<CurlBody>,
    /// Flags that were ignored or only partly taken over, for the user.
    pub notes: Vec<String>,
}

/// `-u user:password`; `password` is `None` when curl would prompt for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicAuth {
    pub user: String,
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurlBody {
    /// `-d`, `--data-raw`, `--data-binary`, `--json`, joined with `&`.
    Text(String),
    /// `-d @path` or `--data-binary @path`: the path as written.
    File(String),
    /// `-F` fields, sent as `multipart/form-data`.
    Form(Vec<FormField>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    pub name: String,
    pub value: FormValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormValue {
    Text(String),
    /// `name=@path`: a file upload with a file name.
    File {
        path: String,
        content_type: Option<String>,
    },
    /// `name=<path`: a text field read from a file.
    Contents {
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurlError {
    UnterminatedQuote,
    /// The command does not start with `curl`.
    NotCurl,
    MissingUrl,
}

impl CurlError {
    /// Stable code; a command line argument the user passed, hence `usage.*`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        "usage.invalid_curl"
    }
}

impl fmt::Display for CurlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnterminatedQuote => write!(f, "the curl command has an unterminated quote"),
            Self::NotCurl => write!(f, "the command does not start with `curl`"),
            Self::MissingUrl => write!(f, "the curl command has no URL"),
        }
    }
}

impl std::error::Error for CurlError {}
