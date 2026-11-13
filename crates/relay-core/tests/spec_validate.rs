//! Validating responses against the documented schema (concept §7.4 "Enrich").

use std::path::Path;

use relay_core::spec::{
    Deviation, LoadOptions, SCHEMA_BODY_LIMIT, SchemaCheck, SchemaOutcome, Spec, check_response,
    load_bytes, load_file,
};

fn fixture(path: &str) -> Spec {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
    load_file(&root.join(path), &LoadOptions::new(&root)).unwrap()
}

fn inline(yaml: &str) -> Spec {
    load_bytes(yaml.as_bytes(), "inline.yaml").unwrap()
}

const JSON: Option<&str> = Some("application/json");

fn check(spec: &Spec, method: &str, url: &str, status: u16, body: &str) -> SchemaCheck {
    check_response(spec, method, url, status, JSON, body.as_bytes())
}

fn messages(check: &SchemaCheck) -> Vec<String> {
    check.deviations.iter().map(Deviation::message).collect()
}

const BOOK_URL: &str = "http://localhost:8787/catalog/books/b-1";

#[test]
fn a_valid_body_matches_the_named_schema() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check(
        &spec,
        "GET",
        BOOK_URL,
        200,
        r#"{"id":"b-1","title":"Dune","genres":["fiction"]}"#,
    );

    assert_eq!(result.outcome, SchemaOutcome::Matches, "{result:?}");
    let operation = result.operation.as_ref().expect("operation");
    assert_eq!(operation.to_string(), "GET /catalog/books/{bookId}");
    assert_eq!(operation.operation_id.as_deref(), Some("getBook"));
    assert_eq!(result.response.as_deref(), Some("200"));
    assert_eq!(result.schema_name.as_deref(), Some("Book"));
    assert_eq!(result.media_type.as_deref(), Some("application/json"));
}

#[test]
fn deviations_name_the_path_the_expectation_and_the_value() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check(
        &spec,
        "GET",
        BOOK_URL,
        200,
        r#"{"id":"b-1","title":42,"genres":["fiction","novel"],"author":{"id":"a-1"}}"#,
    );

    assert_eq!(result.outcome, SchemaOutcome::Deviates);
    assert_eq!(
        messages(&result),
        [
            "author.name: expected required field, got missing",
            "genres[1]: expected one of \"fiction\", \"poetry\", \"history\", got string \"novel\"",
            "title: expected string, got integer 42",
        ]
    );
    assert_eq!(result.deviations[1].pointer, "/genres/1");
    assert_eq!(
        result.finding().as_deref(),
        Some("3 schema deviations: author.name: expected required field, got missing")
    );
}

#[test]
fn array_types_are_described_with_their_items() {
    let spec = inline(
        "openapi: 3.1.0\ninfo: {title: t, version: '1'}\npaths:\n  /me:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema:\n                type: object\n                properties:\n                  groups: {type: array, items: {type: string}}\n",
    );
    let result = check(&spec, "GET", "/me", 200, r#"{"groups":"admin"}"#);

    assert_eq!(
        messages(&result),
        ["groups: expected array<string>, got string \"admin\""]
    );
}

#[test]
fn arrays_of_a_component_are_named_with_brackets() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check(
        &spec,
        "GET",
        "/catalog/books",
        200,
        r#"[{"id":"b-1","title":"Dune"}]"#,
    );

    assert_eq!(result.outcome, SchemaOutcome::Matches, "{result:?}");
    assert_eq!(result.schema_name.as_deref(), Some("Book[]"));
}

#[test]
fn undocumented_status_codes_are_their_own_finding() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check(&spec, "GET", "/catalog/books", 500, "{}");

    assert_eq!(result.outcome, SchemaOutcome::UndocumentedStatus);
    assert!(result.outcome.is_finding());
    assert_eq!(
        result.finding().as_deref(),
        Some("status 500 is not documented for GET /catalog/books (documented: 200)")
    );
}

#[test]
fn ranges_and_default_document_other_codes() {
    let spec = fixture("bookshelf/openapi.yaml");
    let problem = Some("application/problem+json");
    let fallback = check_response(&spec, "GET", BOOK_URL, 503, problem, br#"{"title":"down"}"#);
    let range = check(&spec, "GET", "/catalog/search?q=x", 204, "");

    assert_eq!(
        (
            fallback.outcome,
            fallback.response.as_deref(),
            fallback.schema_name.as_deref()
        ),
        (SchemaOutcome::Matches, Some("default"), Some("Problem"))
    );
    assert_eq!(
        (range.outcome, range.response.as_deref()),
        (SchemaOutcome::NoSchema, Some("2XX"))
    );
}

#[test]
fn a_content_type_the_spec_does_not_document_is_a_deviation() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check_response(
        &spec,
        "GET",
        BOOK_URL,
        200,
        Some("text/html; charset=utf-8"),
        b"<p>",
    );

    assert_eq!(result.outcome, SchemaOutcome::Deviates);
    assert_eq!(
        messages(&result),
        ["body: expected application/json, got text/html"]
    );
}

#[test]
fn non_json_bodies_are_checked_by_content_type_only() {
    let spec = fixture("bookshelf/openapi.yaml");
    let cover = "/catalog/books/b-1/cover";

    let png = check_response(&spec, "GET", cover, 200, Some("image/png"), &[0x89, b'P']);
    let jpeg = check_response(&spec, "GET", cover, 200, Some("image/jpeg"), &[0xff]);

    assert_eq!(png.outcome, SchemaOutcome::Matches);
    assert_eq!(jpeg.outcome, SchemaOutcome::Deviates);
}

#[test]
fn a_json_body_under_a_wildcard_media_type_is_validated() {
    for media_type in ["'*/*'", "'application/*'"] {
        let spec = inline(&format!(
            "openapi: 3.1.0\ninfo: {{title: t, version: '1'}}\npaths:\n  /me:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            {media_type}:\n              schema: {{type: object, required: [id]}}\n"
        ));

        let invalid = check(&spec, "GET", "/me", 200, "{}");
        let valid = check(&spec, "GET", "/me", 200, r#"{"id":"b-1"}"#);

        assert_eq!(
            invalid.outcome,
            SchemaOutcome::Deviates,
            "{media_type}: {invalid:?}"
        );
        assert_eq!(
            valid.outcome,
            SchemaOutcome::Matches,
            "{media_type}: {valid:?}"
        );
    }
}

#[test]
fn a_body_that_is_not_json_is_a_deviation() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check(&spec, "GET", BOOK_URL, 200, "{\"id\": ");

    assert_eq!(result.deviations[0].keyword, "json");
    assert_eq!(result.deviations[0].expected, "JSON");
}

#[test]
fn requests_outside_the_spec_are_not_findings() {
    let spec = fixture("bookshelf/openapi.yaml");
    let result = check(&spec, "GET", "/nowhere", 200, "{}");

    assert_eq!(result.outcome, SchemaOutcome::NotInSpec);
    assert!(!result.outcome.is_finding());
}

#[test]
fn bodies_above_the_limit_are_skipped_with_a_note() {
    let spec = fixture("bookshelf/openapi.yaml");
    let body = vec![b' '; SCHEMA_BODY_LIMIT + 1];
    let result = check_response(&spec, "GET", BOOK_URL, 200, JSON, &body);

    assert_eq!(result.outcome, SchemaOutcome::Skipped);
    assert!(
        result.note.as_deref().unwrap_or("").contains("MiB"),
        "{:?}",
        result.note
    );
}

const NULLABLE: &str = "info: {title: t, version: '1'}\npaths:\n  /me:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema:\n                type: object\n                properties:\n                  nickname: {type: string, nullable: true}\n";

#[test]
fn nullable_in_openapi_3_0_accepts_null() {
    let spec_30 = inline(&format!("openapi: 3.0.3\n{NULLABLE}"));
    let spec_31 = inline(&format!("openapi: 3.1.0\n{NULLABLE}"));

    let in_30 = check(&spec_30, "GET", "/me", 200, r#"{"nickname":null}"#);
    let in_31 = check(&spec_31, "GET", "/me", 200, r#"{"nickname":null}"#);

    assert_eq!(in_30.outcome, SchemaOutcome::Matches, "{in_30:?}");
    assert_eq!(messages(&in_31), ["nickname: expected string, got null"]);
}

#[test]
fn draft_4_exclusive_bounds_apply_to_openapi_3_0() {
    let spec = inline(
        "openapi: 3.0.3\ninfo: {title: t, version: '1'}\npaths:\n  /n:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema: {type: integer, minimum: 1, exclusiveMinimum: true}\n",
    );

    assert_eq!(
        check(&spec, "GET", "/n", 200, "1").outcome,
        SchemaOutcome::Deviates
    );
    assert_eq!(
        check(&spec, "GET", "/n", 200, "2").outcome,
        SchemaOutcome::Matches
    );
}

#[test]
fn write_only_properties_are_not_required_in_responses() {
    let spec = inline(
        "openapi: 3.0.3\ninfo: {title: t, version: '1'}\npaths:\n  /u:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema: {$ref: '#/components/schemas/User'}\ncomponents:\n  schemas:\n    User:\n      type: object\n      required: [name, password]\n      properties:\n        name: {type: string}\n        password: {type: string, writeOnly: true}\n",
    );

    let result = check(&spec, "GET", "/u", 200, r#"{"name":"x"}"#);
    assert_eq!(result.outcome, SchemaOutcome::Matches, "{result:?}");
    assert_eq!(result.schema_name.as_deref(), Some("User"));
}

#[test]
fn swagger_2_schemas_validate_as_draft_4() {
    let spec = fixture("swagger/swagger.json");
    let url = "https://api.bookshelf.example/v0/catalog/books/b-1";

    let valid = check(&spec, "GET", url, 200, r#"{"id":"b-1","title":"Dune"}"#);
    let invalid = check(&spec, "GET", url, 200, r#"{"id":"b-1"}"#);

    assert_eq!(valid.outcome, SchemaOutcome::Matches, "{valid:?}");
    assert_eq!(
        messages(&invalid),
        ["title: expected required field, got missing"]
    );
}

#[test]
fn unresolved_references_are_noted_and_accept_anything() {
    let spec = inline(
        "openapi: 3.1.0\ninfo: {title: t, version: '1'}\npaths:\n  /x:\n    get:\n      responses:\n        '200':\n          description: ok\n          content:\n            application/json:\n              schema: {type: array, items: {$ref: '#/components/schemas/Gone'}}\n",
    );

    let result = check(&spec, "GET", "/x", 200, "[1, 2]");
    assert_eq!(result.outcome, SchemaOutcome::Matches);
    assert!(
        result
            .note
            .as_deref()
            .unwrap_or("")
            .contains("#/components/schemas/Gone"),
        "{result:?}"
    );
}
