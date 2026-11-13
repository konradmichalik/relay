//! "Insert schema check as client.test" (concept §7.4 "Generate"): portable JavaScript
//! in the response handler, so the check also runs in `IntelliJ` and `ijhttp`.

#[path = "runner_support/mod.rs"]
mod support;

use std::path::Path;

use relay_core::report::CheckStatus;
use relay_core::spec::{
    InsertError, LoadOptions, Spec, TextEdit, client_test_script, insert_response_check, load_file,
};
use relay_core::syntax::parse_file;
use support::{run, start_echo, write};

fn bookshelf() -> Spec {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
    load_file(
        &root.join("bookshelf/openapi.yaml"),
        &LoadOptions::new(&root),
    )
    .unwrap()
}

fn operation(spec: &Spec, id: &str) -> usize {
    spec.operations
        .iter()
        .position(|op| op.operation_id.as_deref() == Some(id))
        .expect("operation")
}

fn apply(text: &str, edit: &TextEdit) -> String {
    format!(
        "{}{}{}",
        &text[..edit.offset],
        edit.insert,
        &text[edit.offset..]
    )
}

fn insert(text: &str, script: &str) -> Result<String, InsertError> {
    let parsed = parse_file(Path::new("api.http"), text);
    insert_response_check(&parsed, &parsed.requests[0], script).map(|edit| apply(text, &edit))
}

#[test]
fn the_script_checks_status_and_required_keys() {
    let spec = bookshelf();
    let script = client_test_script(&spec, operation(&spec, "getBook"), 200).expect("script");

    assert_eq!(
        script,
        r#"    client.test("GET /catalog/books/{bookId} returns 200 Book", function () {
        client.assert(response.status === 200, "Expected status 200, got " + response.status);
        var body = response.body;
        client.assert(body !== null && typeof body === "object" && !Array.isArray(body), "Expected a JSON object");
        ["id", "title"].forEach(function (key) {
            client.assert(Object.prototype.hasOwnProperty.call(body, key), "Missing required key " + key);
        });
    });
"#
    );
}

#[test]
fn arrays_check_every_item_and_ranges_check_the_class() {
    let spec = bookshelf();
    let list = client_test_script(&spec, operation(&spec, "listBooks"), 200).expect("list");
    let search = client_test_script(&spec, operation(&spec, "search"), 204).expect("search");

    assert!(
        list.contains("client.assert(Array.isArray(body), \"Expected a JSON array\");"),
        "{list}"
    );
    assert!(list.contains("body.forEach(function (item) {"), "{list}");
    assert!(
        search.contains("client.assert(response.status >= 200 && response.status < 300, \"Expected status 2XX, got \" + response.status);"),
        "{search}"
    );
    assert!(!search.contains("var body"), "{search}");
}

#[test]
fn undocumented_statuses_have_no_script() {
    let spec = bookshelf();
    assert_eq!(
        client_test_script(&spec, operation(&spec, "listBooks"), 500),
        None
    );
}

#[test]
fn a_new_handler_goes_after_the_body_and_before_a_redirect() {
    let text = "### Book\nGET http://h/catalog/books/b-1\nAccept: application/json\n\n>> out.json\n\n### Next\nGET http://h/health\n";

    assert_eq!(
        insert(text, "    client.test();\n").expect("inserted"),
        "### Book\nGET http://h/catalog/books/b-1\nAccept: application/json\n\n> {%\n    client.test();\n%}\n\n>> out.json\n\n### Next\nGET http://h/health\n"
    );
}

#[test]
fn an_inline_handler_gets_the_check_appended() {
    let text = "GET http://h/catalog/books/b-1\n\n> {%\n    client.global.set(\"id\", response.body.id);\n%}\n";

    assert_eq!(
        insert(text, "    client.test();\n").expect("inserted"),
        "GET http://h/catalog/books/b-1\n\n> {%\n    client.global.set(\"id\", response.body.id);\n    client.test();\n%}\n"
    );
}

#[test]
fn crlf_files_keep_their_line_endings() {
    let new_block = "GET http://h/catalog/books/b-1\r\nAccept: application/json\r\n";
    assert_eq!(
        insert(new_block, "    client.test();\n").expect("inserted"),
        "GET http://h/catalog/books/b-1\r\nAccept: application/json\r\n\r\n> {%\r\n    client.test();\r\n%}\r\n"
    );
    let inline = "GET http://h/b\r\n\r\n> {%\r\n    client.log(1);\r\n%}\r\n";
    assert_eq!(
        insert(inline, "    client.test();\n").expect("inserted"),
        "GET http://h/b\r\n\r\n> {%\r\n    client.log(1);\r\n    client.test();\r\n%}\r\n"
    );
}

#[test]
fn a_handler_file_is_left_alone() {
    let text = "GET http://h/catalog/books/b-1\n\n> checks/book.js\n";
    assert_eq!(
        insert(text, "x"),
        Err(InsertError::HandlerFile("checks/book.js".to_owned()))
    );
}

#[tokio::test]
async fn the_inserted_check_runs_in_relay() {
    let spec = bookshelf();
    let script = client_test_script(&spec, operation(&spec, "getBook"), 200).expect("script");
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let good = "%7B%22id%22%3A%22b-1%22%2C%22title%22%3A%22Dune%22%7D";
    let bad = "%7B%22id%22%3A%22b-1%22%7D";
    let text = format!(
        "### Good\nGET {{{{host}}}}/catalog/books/b-1?__body={good}\n\n### Bad\nGET {{{{host}}}}/catalog/books/b-1?__body={bad}\n"
    );
    let parsed = parse_file(&temp.path().join("api.http"), &text);
    let mut edits: Vec<TextEdit> = parsed
        .requests
        .iter()
        .map(|request| insert_response_check(&parsed, request, &script).expect("edit"))
        .collect();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.offset));
    let edited = edits
        .iter()
        .fold(text.clone(), |text, edit| apply(&text, edit));
    let file = write(temp.path(), "api.http", &edited);

    let summary = run(support::options(temp.path(), &host), &[file])
        .await
        .expect("run");

    let statuses: Vec<_> = summary.results.iter().map(|r| r.checks[0].status).collect();
    assert_eq!(statuses, [CheckStatus::Passed, CheckStatus::Failed]);
    assert_eq!(
        summary.results[1].checks[0].message.as_deref(),
        Some("Missing required key title")
    );
}
