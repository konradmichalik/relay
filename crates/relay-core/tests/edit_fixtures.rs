//! Property-style checks of the form edit API over every fixture and conformance case, in the
//! original line endings and converted to CRLF: unchanged values return the identical text, every
//! edit kind re-parses to the intended request, the other requests and every byte outside the
//! edited request stay as they were, and add/remove and move pairs restore the original.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{assert_round_trip, error_kinds};
use relay_core::edit::{FormBody, RequestEdit, RequestForm, apply_edit, request_form};
use relay_core::{ParsedFile, parse_file};

fn collect(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, found);
        } else if path
            .extension()
            .is_some_and(|ext| ext == "http" || ext == "rest")
        {
            found.push(path);
        }
    }
}

/// Every `.http` file under `fixtures/` and `conformance/`, each as written and with CRLF.
fn corpus() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    collect(&root.join("fixtures"), &mut files);
    collect(&root.join("conformance"), &mut files);
    files.sort();
    assert!(files.len() > 40, "corpus found only {} files", files.len());
    files
        .into_iter()
        .flat_map(|file| {
            let text = fs::read_to_string(&file).expect("UTF-8 fixture");
            let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
            let name = file.display().to_string();
            [(name.clone(), text), (format!("{name} (CRLF)"), crlf)]
        })
        .collect()
}

fn parse(text: &str) -> ParsedFile {
    let parsed = parse_file(Path::new("corpus.http"), text);
    assert_round_trip(&parsed, text);
    parsed
}

fn editable_forms(parsed: &ParsedFile) -> Vec<RequestForm> {
    (1..=parsed.requests.len())
        .filter_map(|position| request_form(parsed, position))
        .filter(|form| form.editable)
        .collect()
}

/// Applies `edit` and checks everything outside the edited request; returns the new text.
fn apply_checked(name: &str, text: &str, position: usize, edit: &RequestEdit) -> String {
    let parsed = parse(text);
    let out = apply_edit(&parsed, position, edit)
        .unwrap_or_else(|e| panic!("{name} #{position} {edit:?}: {e}"));
    let after = parse(&out);
    assert_eq!(
        after.requests.len(),
        parsed.requests.len(),
        "{name} {edit:?}"
    );
    assert_eq!(
        error_kinds(&after),
        error_kinds(&parsed),
        "{name} {edit:?}: new errors\n{out}"
    );
    let span = parsed.requests[position - 1].span.range();
    let tail = text.len() - span.end;
    assert_eq!(
        out[..span.start],
        text[..span.start],
        "{name} {edit:?}: bytes before"
    );
    assert_eq!(
        out[out.len() - tail..],
        text[span.end..],
        "{name} {edit:?}: bytes after"
    );
    for (before, now) in parsed.requests.iter().zip(&after.requests) {
        if before.position != position {
            assert_eq!(
                &text[before.span.range()],
                &out[now.span.range()],
                "{name} {edit:?}: request {} changed",
                before.position
            );
        }
    }
    out
}

fn form_after(text: &str, position: usize) -> RequestForm {
    request_form(&parse(text), position).expect("request still there")
}

fn no_op_edits(form: &RequestForm) -> Vec<RequestEdit> {
    let mut edits = vec![
        RequestEdit::SetName {
            name: form.name.clone().unwrap_or_default(),
        },
        RequestEdit::SetUrl {
            url: form.url.clone(),
        },
    ];
    if !form.method_implicit || form.method == "GET" {
        edits.push(RequestEdit::SetMethod {
            method: form.method.clone(),
        });
    }
    edits.extend(
        form.headers
            .iter()
            .enumerate()
            .map(|(index, h)| RequestEdit::SetHeader {
                index,
                name: h.name.clone(),
                value: h.value.clone(),
            }),
    );
    edits.extend(
        form.query
            .iter()
            .enumerate()
            .map(|(index, p)| RequestEdit::SetQueryParam {
                index,
                name: p.name.clone(),
                value: p.value.clone(),
            }),
    );
    match &form.body {
        FormBody::Text { text } => edits.push(RequestEdit::SetBody { text: text.clone() }),
        FormBody::None => edits.push(RequestEdit::SetBody {
            text: String::new(),
        }),
        FormBody::ReadOnly { .. } => {}
    }
    edits
}

#[test]
fn unchanged_values_return_the_identical_text() {
    let mut checked = 0;
    for (name, text) in corpus() {
        let parsed = parse(&text);
        for form in editable_forms(&parsed) {
            for edit in no_op_edits(&form) {
                let out = apply_edit(&parsed, form.position, &edit)
                    .unwrap_or_else(|e| panic!("{name} #{} {edit:?}: {e}", form.position));
                assert_eq!(out, text, "{name} #{} {edit:?}", form.position);
                checked += 1;
            }
        }
    }
    assert!(checked > 300, "only {checked} no-op edits checked");
}

#[test]
fn header_edits_re_parse_and_round_trip() {
    for (name, text) in corpus() {
        for form in editable_forms(&parse(&text)) {
            let at = form.position;
            for (index, header) in form.headers.iter().enumerate() {
                let value = format!("{}-{{{{edited}}}}", header.value);
                let out = apply_checked(
                    &name,
                    &text,
                    at,
                    &RequestEdit::SetHeader {
                        index,
                        name: header.name.clone(),
                        value: value.clone(),
                    },
                );
                assert_eq!(form_after(&out, at).headers[index].value, value, "{name}");
                assert_changed_inside(
                    &text,
                    &out,
                    &parse(&text).requests[at - 1].headers[index].span,
                );
            }
            let added = apply_checked(
                &name,
                &text,
                at,
                &RequestEdit::AddHeader {
                    name: "X-Form".to_owned(),
                    value: "{{token}}".to_owned(),
                },
            );
            let headers = form_after(&added, at).headers;
            assert_eq!(headers.len(), form.headers.len() + 1, "{name}");
            assert_eq!(headers.last().map(|h| h.value.as_str()), Some("{{token}}"));
            let removed = apply_checked(
                &name,
                &added,
                at,
                &RequestEdit::RemoveHeader {
                    index: form.headers.len(),
                },
            );
            assert_eq!(removed, text, "{name}: add then remove");
            if form.headers.len() >= 2 {
                let last = form.headers.len() - 1;
                let moved = apply_checked(
                    &name,
                    &text,
                    at,
                    &RequestEdit::MoveHeader { from: 0, to: last },
                );
                assert_eq!(
                    form_after(&moved, at).headers[last],
                    form.headers[0],
                    "{name}"
                );
                let back = apply_checked(
                    &name,
                    &moved,
                    at,
                    &RequestEdit::MoveHeader { from: last, to: 0 },
                );
                assert_eq!(back, text, "{name}: move there and back");
            }
        }
    }
}

#[test]
fn query_edits_re_parse_and_round_trip() {
    for (name, text) in corpus() {
        for form in editable_forms(&parse(&text)) {
            let at = form.position;
            let added = apply_checked(
                &name,
                &text,
                at,
                &RequestEdit::AddQueryParam {
                    name: "page".to_owned(),
                    value: Some("{{page}}".to_owned()),
                },
            );
            let query = form_after(&added, at).query;
            assert_eq!(query.len(), form.query.len() + 1, "{name}");
            assert_eq!(
                query.last().and_then(|p| p.value.as_deref()),
                Some("{{page}}")
            );
            let removed = apply_checked(
                &name,
                &added,
                at,
                &RequestEdit::RemoveQueryParam {
                    index: form.query.len(),
                },
            );
            // `/a?` loses its empty query once its only parameter is removed again.
            if !form.url.ends_with('?') {
                assert_eq!(removed, text, "{name}: add then remove");
            }
            for (index, param) in form.query.iter().enumerate() {
                let out = apply_checked(
                    &name,
                    &text,
                    at,
                    &RequestEdit::SetQueryParam {
                        index,
                        name: param.name.clone(),
                        value: Some("v2".to_owned()),
                    },
                );
                assert_eq!(
                    form_after(&out, at).query[index].value.as_deref(),
                    Some("v2")
                );
            }
            if form.query.len() >= 2 {
                let moved = apply_checked(
                    &name,
                    &text,
                    at,
                    &RequestEdit::MoveQueryParam { from: 0, to: 1 },
                );
                let back = apply_checked(
                    &name,
                    &moved,
                    at,
                    &RequestEdit::MoveQueryParam { from: 1, to: 0 },
                );
                assert_eq!(back, text, "{name}: move there and back");
            }
        }
    }
}

#[test]
fn method_url_and_name_edits_re_parse_and_round_trip() {
    for (name, text) in corpus() {
        for form in editable_forms(&parse(&text)) {
            let at = form.position;
            let put = apply_checked(
                &name,
                &text,
                at,
                &RequestEdit::SetMethod {
                    method: "PUT".to_owned(),
                },
            );
            assert_eq!(form_after(&put, at).method, "PUT", "{name}");
            if !form.method_implicit {
                let back = apply_checked(
                    &name,
                    &put,
                    at,
                    &RequestEdit::SetMethod {
                        method: form.method.clone(),
                    },
                );
                assert_eq!(back, text, "{name}: method there and back");
            }

            let url = format!(
                "{}/x",
                form.url.split(['?', '#']).next().unwrap_or_default()
            );
            let moved = apply_checked(&name, &text, at, &RequestEdit::SetUrl { url: url.clone() });
            assert_eq!(form_after(&moved, at).url, url, "{name}");
            let back = apply_checked(
                &name,
                &moved,
                at,
                &RequestEdit::SetUrl {
                    url: form.url.clone(),
                },
            );
            // A replacement across continuation lines joins them; a one-line URL comes back as it was.
            let url_span = parse(&text).requests[at - 1].url.span;
            if !text[url_span.range()].contains('\n') {
                assert_eq!(back, text, "{name}: url there and back");
            }

            let renamed = apply_checked(
                &name,
                &text,
                at,
                &RequestEdit::SetName {
                    name: "Form edit".to_owned(),
                },
            );
            assert_eq!(
                form_after(&renamed, at).name.as_deref(),
                Some("Form edit"),
                "{name}"
            );
            let original = form.name.clone().unwrap_or_default();
            let back = apply_checked(
                &name,
                &renamed,
                at,
                &RequestEdit::SetName { name: original },
            );
            assert_eq!(back, text, "{name}: name there and back");
        }
    }
}

#[test]
fn body_edits_re_parse_and_round_trip() {
    for (name, text) in corpus() {
        for form in editable_forms(&parse(&text)) {
            let at = form.position;
            if matches!(form.body, FormBody::ReadOnly { .. }) {
                continue;
            }
            let json = "{\n  \"id\": \"{{id}}\"\n}";
            let with_body = apply_checked(
                &name,
                &text,
                at,
                &RequestEdit::SetBody {
                    text: json.to_owned(),
                },
            );
            assert_eq!(
                form_after(&with_body, at).body,
                FormBody::Text {
                    text: json.to_owned()
                },
                "{name}"
            );
            let without = apply_checked(
                &name,
                &with_body,
                at,
                &RequestEdit::SetBody {
                    text: String::new(),
                },
            );
            assert_eq!(form_after(&without, at).body, FormBody::None, "{name}");
            if let FormBody::Text { text: old } = &form.body {
                let back = apply_checked(
                    &name,
                    &with_body,
                    at,
                    &RequestEdit::SetBody { text: old.clone() },
                );
                assert_eq!(back, text, "{name}: body there and back");
            }
        }
    }
}

/// The edit changed only bytes inside `span` (common prefix and suffix cover the rest).
fn assert_changed_inside(before: &str, after: &str, span: &relay_core::Span) {
    let prefix = before
        .bytes()
        .zip(after.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = before
        .bytes()
        .rev()
        .zip(after.bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    assert!(prefix >= span.start.offset, "changed before the header");
    assert!(
        before.len() - suffix <= span.end.offset,
        "changed after the header"
    );
}
