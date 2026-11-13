//! Structured edits of one request for the form view (concept §5.2, §9.3).
//!
//! [`request_form`] reads a request into the values the form shows; [`apply_edit`] writes one
//! [`RequestEdit`] back and returns the new file text. The edit is lossless: it replaces only the
//! bytes of the part it changes (a header value, one query parameter, the body), so comments,
//! blank lines, directives, ordering, line endings, `{{variables}}` and every byte outside the
//! request stay as they were. A value equal to the current one returns the text unchanged.
//!
//! Every result is parsed again before it is returned. When the request no longer reads back as
//! intended, or another request, the request count or the errors change, the edit is refused
//! (`edit.unsupported`), so the form never writes syntax that `IntelliJ` reads differently.

mod apply;
mod form;
pub(crate) mod lines;
mod query;
mod url;
mod validate;

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::diagnostic::Severity;
use crate::syntax::{ParsedFile, parse_file};

pub use form::{
    FormBody, FormHeader, QueryParam, ReadOnlyKind, ReadOnlyPart, RequestForm, request_form,
};

/// One change made in the form. Indices are 0-based positions in [`RequestForm`]'s lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RequestEdit {
    /// Writes the `# @name` value or the `###` title; empty removes both.
    SetName {
        name: String,
    },
    SetMethod {
        method: String,
    },
    SetUrl {
        url: String,
    },
    SetQueryParam {
        index: usize,
        name: String,
        value: Option<String>,
    },
    AddQueryParam {
        name: String,
        value: Option<String>,
    },
    RemoveQueryParam {
        index: usize,
    },
    MoveQueryParam {
        from: usize,
        to: usize,
    },
    SetHeader {
        index: usize,
        name: String,
        value: String,
    },
    AddHeader {
        name: String,
        value: String,
    },
    RemoveHeader {
        index: usize,
    },
    MoveHeader {
        from: usize,
        to: usize,
    },
    /// Replaces the inline body; empty removes it.
    SetBody {
        text: String,
    },
}

/// Why an edit was refused; `kind` is a stable `edit.*` code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditError {
    pub kind: &'static str,
    pub message: String,
}

impl EditError {
    fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for EditError {}

fn unsupported() -> EditError {
    EditError::new(
        "edit.unsupported",
        "this change cannot be written without touching other parts of the file; edit it in the text",
    )
}

fn read_only(what: &str) -> EditError {
    EditError::new("edit.read_only", format!("{what} is edited in the text"))
}

/// Applies `edit` to the request at `position` (1-based) and returns the whole new text.
pub fn apply_edit(
    parsed: &ParsedFile,
    position: usize,
    edit: &RequestEdit,
) -> Result<String, EditError> {
    let request = position
        .checked_sub(1)
        .and_then(|i| parsed.requests.get(i))
        .ok_or_else(|| {
            EditError::new(
                "edit.unknown_request",
                format!("the file has no request {position}"),
            )
        })?;
    let form = form::build(parsed, request);
    let expected = expected(&form, edit)?;
    if same_values(&expected, &form) {
        return Ok(parsed.source.clone());
    }
    if !form.editable {
        return Err(read_only("a request with errors or another protocol"));
    }
    check(edit)?;
    let splices = apply::Target::new(parsed, request).splices(&form, edit)?;
    let text = lines::apply(&parsed.source, splices);
    verify(parsed, position, &text, &expected)?;
    Ok(text)
}

fn out_of_range(index: usize, len: usize) -> Result<(), EditError> {
    if index < len {
        return Ok(());
    }
    Err(EditError::new(
        "edit.out_of_range",
        format!("there is no entry {index}; the list has {len}"),
    ))
}

fn moved<T>(items: &mut Vec<T>, from: usize, to: usize) -> Result<(), EditError> {
    out_of_range(from, items.len())?;
    out_of_range(to, items.len())?;
    let item = items.remove(from);
    items.insert(to, item);
    Ok(())
}

fn trimmed(value: Option<&String>) -> Option<String> {
    value.map(|v| v.trim().to_owned())
}

/// The form as it should read after `edit`, with the values the parser will see (trimmed).
fn expected(form: &RequestForm, edit: &RequestEdit) -> Result<RequestForm, EditError> {
    let mut next = form.clone();
    let mut query = form.query.clone();
    let mut set_query = false;
    match edit {
        RequestEdit::SetName { name } => {
            next.name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        }
        RequestEdit::SetMethod { method } => {
            let method = method.trim();
            if !(form.method_implicit && method == "GET") {
                method.clone_into(&mut next.method);
                next.method_implicit = false;
            }
        }
        RequestEdit::SetUrl { url } => {
            url.trim().clone_into(&mut next.url);
            next.query = query::params(&next.url);
        }
        RequestEdit::SetQueryParam { index, name, value } => {
            out_of_range(*index, query.len())?;
            query[*index] = QueryParam {
                name: name.trim().to_owned(),
                value: trimmed(value.as_ref()),
            };
            set_query = true;
        }
        RequestEdit::AddQueryParam { name, value } => {
            query.push(QueryParam {
                name: name.trim().to_owned(),
                value: trimmed(value.as_ref()),
            });
            set_query = true;
        }
        RequestEdit::RemoveQueryParam { index } => {
            out_of_range(*index, query.len())?;
            query.remove(*index);
            set_query = true;
        }
        RequestEdit::MoveQueryParam { from, to } => {
            moved(&mut query, *from, *to)?;
            set_query = true;
        }
        RequestEdit::SetHeader { index, name, value } => {
            out_of_range(*index, form.headers.len())?;
            next.headers[*index] = FormHeader {
                name: name.trim().to_owned(),
                value: value.trim().to_owned(),
            };
        }
        RequestEdit::AddHeader { name, value } => next.headers.push(FormHeader {
            name: name.trim().to_owned(),
            value: value.trim().to_owned(),
        }),
        RequestEdit::RemoveHeader { index } => {
            out_of_range(*index, form.headers.len())?;
            next.headers.remove(*index);
        }
        RequestEdit::MoveHeader { from, to } => moved(&mut next.headers, *from, *to)?,
        RequestEdit::SetBody { text } => {
            if matches!(form.body, FormBody::ReadOnly { .. }) {
                return Err(read_only("a body with file parts"));
            }
            let text = form::normalize_body(text);
            next.body = if text.is_empty() {
                FormBody::None
            } else {
                FormBody::Text { text }
            };
        }
    }
    if set_query {
        next.url = query::with_params(&form.url, &query);
        next.query = query;
    }
    Ok(next)
}

fn check(edit: &RequestEdit) -> Result<(), EditError> {
    match edit {
        RequestEdit::SetName { name } => validate::one_line("the name", name),
        RequestEdit::SetMethod { method } => validate::method(method.trim()),
        RequestEdit::SetUrl { url } => validate::url(url.trim()),
        RequestEdit::SetQueryParam { name, value, .. } => {
            validate::query_param(name.trim(), value.as_deref().map(str::trim))
        }
        RequestEdit::AddQueryParam { name, value } => {
            if name.trim().is_empty() {
                return Err(EditError::new(
                    "edit.invalid_value",
                    "a query parameter needs a name",
                ));
            }
            validate::query_param(name.trim(), value.as_deref().map(str::trim))
        }
        RequestEdit::SetHeader { name, value, .. } | RequestEdit::AddHeader { name, value } => {
            validate::header(name.trim(), value.trim())
        }
        RequestEdit::SetBody { text } => validate::body(&form::normalize_body(text)),
        RequestEdit::RemoveQueryParam { .. }
        | RequestEdit::MoveQueryParam { .. }
        | RequestEdit::RemoveHeader { .. }
        | RequestEdit::MoveHeader { .. } => Ok(()),
    }
}

/// The values the form edits; position-dependent parts such as lines and the key are left out.
fn same_values(a: &RequestForm, b: &RequestForm) -> bool {
    a.name == b.name
        && a.method == b.method
        && a.method_implicit == b.method_implicit
        && a.url == b.url
        && a.query == b.query
        && a.headers == b.headers
        && body_text(&a.body) == body_text(&b.body)
}

/// The body without its line number, which moves when lines above it are added or removed.
fn body_text(body: &FormBody) -> Option<&str> {
    match body {
        FormBody::None => None,
        FormBody::Text { text } | FormBody::ReadOnly { text, .. } => Some(text),
    }
}

fn error_count(parsed: &ParsedFile) -> usize {
    parsed
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count()
}

/// Parses the result and refuses it unless the request reads back as `expected` and nothing
/// else in the file changed meaning.
fn verify(
    parsed: &ParsedFile,
    position: usize,
    text: &str,
    expected: &RequestForm,
) -> Result<(), EditError> {
    let after = parse_file(&parsed.path, text);
    if after.requests.len() != parsed.requests.len() || error_count(&after) > error_count(parsed) {
        return Err(unsupported());
    }
    let others_kept = parsed
        .requests
        .iter()
        .zip(&after.requests)
        .filter(|(before, _)| before.position != position)
        .all(|(before, now)| parsed.source[before.span.range()] == text[now.span.range()]);
    let actual = request_form(&after, position).ok_or_else(unsupported)?;
    let parts = |form: &RequestForm| -> Vec<(ReadOnlyKind, String)> {
        form.read_only
            .iter()
            .map(|p| (p.kind, p.text.clone()))
            .collect()
    };
    if !others_kept
        || !actual.editable
        || !same_values(&actual, expected)
        || parts(&actual) != parts(expected)
    {
        return Err(unsupported());
    }
    Ok(())
}
