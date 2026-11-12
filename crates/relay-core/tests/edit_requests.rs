mod common;

use common::parse;
use relay_core::edit::{FormBody, ReadOnlyKind, RequestEdit, apply_edit, request_form};

fn edit(text: &str, position: usize, edit: &RequestEdit) -> String {
    apply_edit(&parse(text), position, edit).unwrap_or_else(|e| panic!("{edit:?}: {e}"))
}

fn rejected(text: &str, position: usize, edit: &RequestEdit) -> &'static str {
    match apply_edit(&parse(text), position, edit) {
        Ok(out) => panic!("{edit:?} should be rejected, got:\n{out}"),
        Err(error) => error.kind,
    }
}

fn header(index: usize, name: &str, value: &str) -> RequestEdit {
    RequestEdit::SetHeader {
        index,
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

fn add_header(name: &str, value: &str) -> RequestEdit {
    RequestEdit::AddHeader {
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

fn add_param(name: &str, value: Option<&str>) -> RequestEdit {
    RequestEdit::AddQueryParam {
        name: name.to_owned(),
        value: value.map(str::to_owned),
    }
}

fn body(text: &str) -> RequestEdit {
    RequestEdit::SetBody {
        text: text.to_owned(),
    }
}

const LOGIN: &str = "### Login\n# a comment\nPOST {{host}}/login?x=1 HTTP/1.1\nContent-Type: application/json\nX-Trace:   1\n\n{\"a\": 1}\n\n> {% client.test(\"ok\", () => {}); %}\n\n### Next\nGET {{host}}/next\n";

#[test]
fn form_lists_the_parts_of_a_request() {
    let form = request_form(&parse(LOGIN), 1).expect("form");
    assert_eq!(form.name.as_deref(), Some("Login"));
    assert_eq!(form.method, "POST");
    assert_eq!(form.url, "{{host}}/login?x=1");
    assert_eq!(form.query.len(), 1);
    assert_eq!(form.query[0].name, "x");
    assert_eq!(form.query[0].value.as_deref(), Some("1"));
    assert_eq!(form.headers.len(), 2);
    assert_eq!(form.headers[1].value, "1");
    assert_eq!(
        form.body,
        FormBody::Text {
            text: "{\"a\": 1}".to_owned()
        }
    );
    assert_eq!(form.read_only.len(), 1);
    assert_eq!(form.read_only[0].kind, ReadOnlyKind::ResponseHandler);
    assert_eq!(form.read_only[0].line, 9);
    assert!(form.editable);
}

#[test]
fn header_value_change_touches_only_the_value() {
    let out = edit(LOGIN, 1, &header(1, "X-Trace", "2"));
    assert_eq!(out, LOGIN.replace("X-Trace:   1", "X-Trace:   2"));
}

#[test]
fn header_name_change_touches_only_the_name() {
    let out = edit(LOGIN, 1, &header(1, "X-Request", "1"));
    assert_eq!(out, LOGIN.replace("X-Trace:   1", "X-Request:   1"));
}

#[test]
fn added_header_follows_the_last_header_with_the_file_line_ending() {
    let crlf = LOGIN.replace('\n', "\r\n");
    let out = edit(&crlf, 1, &add_header("Accept", "*/*"));
    assert_eq!(
        out,
        crlf.replace("X-Trace:   1\r\n", "X-Trace:   1\r\nAccept: */*\r\n")
    );
}

#[test]
fn added_header_without_headers_follows_the_request_line() {
    let out = edit("GET {{host}}/a", 1, &add_header("Accept", "*/*"));
    assert_eq!(out, "GET {{host}}/a\nAccept: */*");
}

#[test]
fn removed_header_takes_its_line_along() {
    let out = edit(LOGIN, 1, &RequestEdit::RemoveHeader { index: 0 });
    assert_eq!(out, LOGIN.replace("Content-Type: application/json\n", ""));
    let last = "GET /a\nA: 1\nB: 2";
    assert_eq!(
        edit(last, 1, &RequestEdit::RemoveHeader { index: 1 }),
        "GET /a\nA: 1"
    );
}

#[test]
fn moved_header_keeps_its_own_spelling_and_the_comments_in_between() {
    let text = "GET /a\nA:1\n# keep\nB:  2\nC: 3\n";
    let out = edit(text, 1, &RequestEdit::MoveHeader { from: 2, to: 0 });
    assert_eq!(out, "GET /a\nC: 3\n# keep\nA:1\nB:  2\n");
}

#[test]
fn query_parameters_are_added_set_and_removed_in_place() {
    let text = "GET {{host}}/a#top\nAccept: */*\n";
    let one = edit(text, 1, &add_param("q", Some("{{term}}")));
    assert_eq!(one, "GET {{host}}/a?q={{term}}#top\nAccept: */*\n");
    let two = edit(&one, 1, &add_param("flag", None));
    assert_eq!(two, "GET {{host}}/a?q={{term}}&flag#top\nAccept: */*\n");
    let set = edit(
        &two,
        1,
        &RequestEdit::SetQueryParam {
            index: 0,
            name: "q".to_owned(),
            value: Some("dune".to_owned()),
        },
    );
    assert_eq!(set, "GET {{host}}/a?q=dune&flag#top\nAccept: */*\n");
    let removed = edit(&set, 1, &RequestEdit::RemoveQueryParam { index: 0 });
    assert_eq!(removed, "GET {{host}}/a?flag#top\nAccept: */*\n");
    let empty = edit(&removed, 1, &RequestEdit::RemoveQueryParam { index: 0 });
    assert_eq!(empty, text);
}

#[test]
fn multi_line_query_keeps_its_layout() {
    let text = "GET https://example.test/api\n    ?page=1\n    &size=10\n    &sort=asc HTTP/2\nAccept: */*\n";
    let removed = edit(text, 1, &RequestEdit::RemoveQueryParam { index: 1 });
    assert_eq!(
        removed,
        "GET https://example.test/api\n    ?page=1\n    &sort=asc HTTP/2\nAccept: */*\n"
    );
    let set = edit(
        text,
        1,
        &RequestEdit::SetQueryParam {
            index: 2,
            name: "sort".to_owned(),
            value: Some("desc".to_owned()),
        },
    );
    assert_eq!(set, text.replace("sort=asc", "sort=desc"));
    let moved = edit(text, 1, &RequestEdit::MoveQueryParam { from: 2, to: 1 });
    assert_eq!(
        moved,
        "GET https://example.test/api\n    ?page=1\n    &sort=asc\n    &size=10 HTTP/2\nAccept: */*\n"
    );
}

#[test]
fn url_edit_changes_only_the_differing_characters() {
    let text = "GET https://example.test/api\n    /items\n    ?page=1\nAccept: */*\n";
    let out = edit(
        text,
        1,
        &RequestEdit::SetUrl {
            url: "https://example.test/api/books?page=1".to_owned(),
        },
    );
    assert_eq!(out, text.replace("/items", "/books"));
}

#[test]
fn method_is_replaced_or_written_before_a_short_form_url() {
    let set = |text: &str, method: &str| {
        edit(
            text,
            1,
            &RequestEdit::SetMethod {
                method: method.to_owned(),
            },
        )
    };
    assert_eq!(
        set(LOGIN, "PUT"),
        LOGIN.replace("POST {{host}}", "PUT {{host}}")
    );
    assert_eq!(set("{{host}}/ping\n", "POST"), "POST {{host}}/ping\n");
    assert_eq!(set("{{host}}/ping\n", "GET"), "{{host}}/ping\n");
    assert_eq!(
        rejected(
            "GET /a\n",
            1,
            &RequestEdit::SetMethod {
                method: "get it".to_owned()
            }
        ),
        "edit.invalid_value"
    );
}

#[test]
fn name_edits_use_the_name_tag_the_title_or_a_new_tag() {
    let set = |text: &str, name: &str| {
        edit(
            text,
            1,
            &RequestEdit::SetName {
                name: name.to_owned(),
            },
        )
    };
    assert_eq!(
        set(LOGIN, "Sign in"),
        LOGIN.replace("### Login", "### Sign in")
    );
    assert_eq!(set(LOGIN, ""), LOGIN.replacen("### Login", "###", 1));
    let tagged = "# @name login\nGET /a\n";
    assert_eq!(set(tagged, "signIn"), "# @name signIn\nGET /a\n");
    assert_eq!(set(tagged, ""), "GET /a\n");
    let handler = "# note\n< {% request.variables.set('a', 1) %}\nGET /a\n";
    assert_eq!(
        set(handler, "first"),
        "# note\n# @name first\n< {% request.variables.set('a', 1) %}\nGET /a\n"
    );
}

#[test]
fn body_is_replaced_added_and_removed() {
    let replaced = edit(LOGIN, 1, &body("{\n  \"a\": 2\n}"));
    assert_eq!(replaced, LOGIN.replace("{\"a\": 1}", "{\n  \"a\": 2\n}"));
    let crlf = LOGIN.replace('\n', "\r\n");
    let replaced = edit(&crlf, 1, &body("{\n  \"a\": 2\n}\n\n"));
    assert_eq!(replaced, crlf.replace("{\"a\": 1}", "{\r\n  \"a\": 2\r\n}"));

    let removed = edit(LOGIN, 1, &body(""));
    assert_eq!(removed, LOGIN.replace("\n{\"a\": 1}\n", ""));

    assert_eq!(
        edit("POST /a\nA: 1\n\n###\nGET /b\n", 1, &body("x")),
        "POST /a\nA: 1\n\nx\n\n###\nGET /b\n"
    );
    assert_eq!(edit("POST /a\nA: 1", 1, &body("x")), "POST /a\nA: 1\n\nx\n");
    assert_eq!(
        edit("POST /a\n> {% client.log(1) %}\n", 1, &body("x")),
        "POST /a\n\nx\n\n> {% client.log(1) %}\n"
    );
}

#[test]
fn body_lines_that_would_change_the_structure_are_rejected() {
    for text in [
        "a\n### b",
        "a\n> {% x %}",
        "a\n< ./file.json",
        "a\n>> out.json",
    ] {
        assert_eq!(
            rejected(LOGIN, 1, &body(text)),
            "edit.invalid_value",
            "{text}"
        );
    }
}

#[test]
fn file_bodies_and_invalid_requests_are_read_only() {
    let multipart = "POST /upload\nContent-Type: multipart/form-data; boundary=b\n\n--b\nContent-Disposition: form-data; name=\"f\"; filename=\"a.txt\"\n\n< ./a.txt\n--b--\n";
    let form = request_form(&parse(multipart), 1).expect("form");
    assert!(matches!(form.body, FormBody::ReadOnly { .. }));
    assert_eq!(rejected(multipart, 1, &body("x")), "edit.read_only");
    let header_edit = edit(multipart, 1, &add_header("X-A", "1"));
    assert!(header_edit.contains("boundary=b\nX-A: 1\n\n--b"));

    let invalid = "GET /a\nnot a header\n";
    assert!(!request_form(&parse(invalid), 1).expect("form").editable);
    assert_eq!(
        rejected(invalid, 1, &add_header("A", "1")),
        "edit.read_only"
    );
}

#[test]
fn values_that_would_break_the_line_are_rejected() {
    for edit in [
        header(0, "Bad Name", "1"),
        header(0, "Bad:Name", "1"),
        header(0, "#Name", "1"),
        header(0, "Name", "a\nb"),
        add_header("", "1"),
        add_param("a\nb", None),
        add_param("a&b", Some("1")),
        add_param("a", Some("x#y")),
        add_param("a=b", None),
        RequestEdit::SetUrl {
            url: "/a\nb".to_owned(),
        },
        RequestEdit::SetUrl { url: String::new() },
        RequestEdit::SetName {
            name: "a\nb".to_owned(),
        },
    ] {
        assert_eq!(rejected(LOGIN, 1, &edit), "edit.invalid_value", "{edit:?}");
    }
    assert_eq!(
        rejected(LOGIN, 1, &RequestEdit::RemoveHeader { index: 5 }),
        "edit.out_of_range"
    );
    assert_eq!(rejected(LOGIN, 9, &body("x")), "edit.unknown_request");
}

#[test]
fn a_url_that_would_read_as_a_version_is_refused() {
    assert_eq!(
        rejected(
            "GET /a\n",
            1,
            &RequestEdit::SetUrl {
                url: "/a HTTP/1.1".to_owned()
            }
        ),
        "edit.unsupported"
    );
}

#[test]
fn variables_with_spaces_stay_allowed() {
    let out = edit(
        LOGIN,
        1,
        &RequestEdit::SetUrl {
            url: "{{ host }}/login?x=1".to_owned(),
        },
    );
    assert!(out.contains("POST {{ host }}/login?x=1 HTTP/1.1"));
}

#[test]
fn unchanged_values_return_the_text_unchanged() {
    let crlf = LOGIN.replace('\n', "\r\n");
    for edit in [
        header(1, "X-Trace", "1"),
        body("{\"a\": 1}\n"),
        RequestEdit::SetName {
            name: "Login".to_owned(),
        },
    ] {
        assert_eq!(
            apply_edit(&parse(&crlf), 1, &edit).expect("no-op"),
            crlf,
            "{edit:?}"
        );
    }
}
