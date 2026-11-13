//! Matching resolved requests to operations (concept §7.3).

use std::path::Path;

use relay_core::spec::{LoadOptions, OperationMatch, Spec, SpecMatch, load_bytes, load_file};

fn bookshelf() -> Spec {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
    load_file(
        &root.join("bookshelf/openapi.yaml"),
        &LoadOptions::new(&root),
    )
    .unwrap()
}

fn swagger() -> Spec {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
    load_file(&root.join("swagger/swagger.json"), &LoadOptions::new(&root)).unwrap()
}

fn inline(yaml: &str) -> Spec {
    load_bytes(yaml.as_bytes(), "inline.yaml").unwrap()
}

#[track_caller]
fn matched<'a>(spec: &'a Spec, method: &str, url: &str) -> (&'a str, OperationMatch) {
    match spec.match_request(method, url) {
        SpecMatch::Matched(found) => {
            let op = &spec.operations[found.operation];
            (op.operation_id.as_deref().unwrap_or(&op.path), found)
        }
        other => panic!("{method} {url}: {other:?}"),
    }
}

#[track_caller]
fn op_id(spec: &Spec, method: &str, url: &str) -> String {
    matched(spec, method, url).0.to_owned()
}

fn params(found: &OperationMatch) -> Vec<(&str, &str)> {
    found
        .path_params
        .iter()
        .map(|p| (p.name.as_str(), p.value.as_str()))
        .collect()
}

#[test]
fn host_and_port_match_a_server() {
    let spec = bookshelf();
    let (id, found) = matched(&spec, "GET", "http://localhost:8787/catalog/books/b-1042");
    assert_eq!(id, "getBook");
    assert!(found.host_matched);
    assert_eq!(found.server.as_deref(), Some("http://localhost:8787"));
    assert_eq!(params(&found), [("bookId", "b-1042")]);
}

#[test]
fn server_variables_expand_with_defaults_and_enums() {
    let spec = bookshelf();
    for url in [
        "https://eu.bookshelf.example/v1/catalog/books",
        "https://US.bookshelf.example:443/v1/catalog/books",
    ] {
        let (id, found) = matched(&spec, "GET", url);
        assert_eq!(id, "listBooks", "{url}");
        assert!(found.host_matched, "{url}");
    }
    let (_, found) = matched(
        &spec,
        "GET",
        "https://us.bookshelf.example/v1/catalog/books",
    );
    assert_eq!(
        found.server.as_deref(),
        Some("https://us.bookshelf.example/v1")
    );
}

#[test]
fn other_hosts_fall_back_to_the_path() {
    let spec = bookshelf();
    let (id, found) = matched(&spec, "GET", "https://bookshelf.ddev.site/v1/loans/l-305");
    assert_eq!(id, "getLoan");
    assert!(!found.host_matched);
    assert_eq!(
        found.server.as_deref(),
        Some("https://eu.bookshelf.example/v1"),
        "the base path was stripped"
    );
    let (id, found) = matched(&spec, "GET", "https://bookshelf.ddev.site/loans/l-305");
    assert_eq!(id, "getLoan");
    assert!(!found.host_matched);
    assert_eq!(id, "getLoan");
    assert_eq!(
        id,
        matched(&spec, "GET", "/loans/l-305").0,
        "bare paths too"
    );
}

#[test]
fn literal_segments_beat_parameters() {
    let spec = bookshelf();
    assert_eq!(
        op_id(&spec, "GET", "http://localhost:8787/loans/overdue"),
        "listOverdueLoans"
    );
    assert_eq!(
        op_id(&spec, "GET", "http://localhost:8787/loans/l-305"),
        "getLoan"
    );
    assert_eq!(
        op_id(&spec, "GET", "http://localhost:8787/shelves/shared"),
        "listSharedShelves"
    );
    assert_eq!(
        op_id(&spec, "GET", "http://localhost:8787/shelves/shared/books"),
        "listShelfBooks"
    );
}

#[test]
fn trailing_slashes_queries_and_fragments_are_ignored() {
    let spec = bookshelf();
    for url in [
        "http://localhost:8787/catalog/books/",
        "http://localhost:8787/catalog/books?limit=2&page=2",
        "http://localhost:8787/catalog/books/?id=b-1042#top",
        "http://localhost:8787//catalog//books",
    ] {
        assert_eq!(op_id(&spec, "GET", url), "listBooks", "{url}");
    }
    assert_eq!(
        spec.match_request("GET", "http://localhost:8787/"),
        SpecMatch::NotInSpec { methods: vec![] }
    );
}

#[test]
fn path_segments_are_percent_decoded_one_by_one() {
    let spec = bookshelf();
    let (_, found) = matched(&spec, "GET", "http://localhost:8787/catalog/books/b%2D1042");
    assert_eq!(params(&found), [("bookId", "b-1042")]);
    let (_, found) = matched(
        &spec,
        "GET",
        "http://localhost:8787/shelves/evening%20reading/books",
    );
    assert_eq!(params(&found), [("shelf", "evening reading")]);
    let (id, found) = matched(&spec, "GET", "http://localhost:8787/shelves/a%2Fb/books");
    assert_eq!(id, "listShelfBooks", "%2F stays inside its segment");
    assert_eq!(params(&found), [("shelf", "a/b")]);
    assert_eq!(
        op_id(&spec, "GET", "http://localhost:8787/%63atalog/books"),
        "listBooks"
    );
}

#[test]
fn other_methods_are_not_in_spec_with_a_hint() {
    let spec = bookshelf();
    assert_eq!(
        op_id(&spec, "delete", "http://localhost:8787/loans/l-1"),
        "returnLoan"
    );
    assert_eq!(
        spec.match_request("PATCH", "http://localhost:8787/loans/l-1"),
        SpecMatch::NotInSpec {
            methods: vec!["DELETE".into(), "GET".into()]
        }
    );
    assert_eq!(
        spec.match_request("POST", "http://localhost:8787/loans"),
        SpecMatch::NotInSpec {
            methods: vec!["GET".into()]
        }
    );
    assert_eq!(
        spec.match_request("GET", "http://localhost:8787/nowhere"),
        SpecMatch::NotInSpec { methods: vec![] }
    );
    assert_eq!(
        spec.match_request("GET", "http://localhost:8787/catalog/books/b-1/cover/large"),
        SpecMatch::NotInSpec { methods: vec![] }
    );
}

#[test]
fn equal_templates_are_ambiguous() {
    let spec = inline(
        "openapi: 3.0.3\npaths:\n  /books/{id}:\n    get: {operationId: a}\n  /books/{bookId}:\n    get: {operationId: b}\n  /books/new:\n    get: {operationId: c}\n",
    );
    let SpecMatch::Ambiguous { candidates } = spec.match_request("GET", "/books/1") else {
        panic!("expected ambiguous");
    };
    let ids: Vec<&str> = candidates
        .iter()
        .map(|c| {
            spec.operations[c.operation]
                .operation_id
                .as_deref()
                .unwrap()
        })
        .collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(op_id(&spec, "GET", "/books/new"), "c");
}

#[test]
fn literal_segments_win_from_the_left() {
    let spec = inline(
        "openapi: 3.0.3\npaths:\n  /a/{x}/c:\n    get: {operationId: late}\n  /{y}/b/c:\n    get: {operationId: none}\n  /a/b/{z}:\n    get: {operationId: early}\n",
    );
    assert_eq!(op_id(&spec, "GET", "/a/b/c"), "early");
}

#[test]
fn mixed_segments_rank_between_literals_and_parameters() {
    let spec = inline(
        "openapi: 3.1.0\npaths:\n  /files/{name}:\n    get: {operationId: plain}\n  /files/{name}.json:\n    get: {operationId: json}\n  /files/index.json:\n    get: {operationId: index}\n",
    );
    let (id_json, found) = matched(&spec, "GET", "/files/report.json");
    assert_eq!(id_json, "json");
    assert_eq!(params(&found), [("name", "report")]);
    assert_eq!(op_id(&spec, "GET", "/files/index.json"), "index");
    assert_eq!(op_id(&spec, "GET", "/files/report.xml"), "plain");
}

#[test]
fn relative_server_base_paths() {
    let spec = inline(
        "openapi: 3.0.3\nservers:\n  - url: /api/v2/\npaths:\n  /books:\n    get: {operationId: list}\n  /api/v2/books:\n    get: {operationId: literal}\n",
    );
    let (id, found) = matched(&spec, "GET", "https://any.example/api/v2/books");
    assert_eq!(
        id, "list",
        "a stripped server path ranks above the whole path"
    );
    assert_eq!(found.server.as_deref(), Some("/api/v2/"));
    let (id, found) = matched(&spec, "GET", "https://any.example/books");
    assert_eq!(id, "list");
    assert_eq!(
        found.server, None,
        "no server path matched; the whole path was used"
    );
}

#[test]
fn host_matches_rank_above_path_only_matches() {
    let spec = inline(
        "openapi: 3.0.3\nservers:\n  - url: https://a.example/v1\n  - url: https://b.example\npaths:\n  /v1/x:\n    get: {operationId: on_b}\n  /x:\n    get: {operationId: on_a}\n",
    );
    let (id, found) = matched(&spec, "GET", "https://b.example/v1/x");
    assert_eq!(id, "on_b");
    assert!(found.host_matched);
    assert_eq!(op_id(&spec, "GET", "https://a.example/v1/x"), "on_a");
    assert_eq!(
        op_id(&spec, "GET", "http://localhost/v1/x"),
        "on_a",
        "longer stripped path wins without a host"
    );
}

#[test]
fn operation_servers_override_the_spec_servers() {
    let spec = inline(
        "openapi: 3.0.3\nservers:\n  - url: https://api.example/v1\npaths:\n  /upload:\n    servers:\n      - url: https://files.example/u\n    post: {operationId: upload}\n  /books:\n    get: {operationId: books}\n",
    );
    let (id, found) = matched(&spec, "POST", "https://files.example/u/upload");
    assert_eq!(id, "upload");
    assert!(found.host_matched);
    assert_eq!(
        spec.operations[found.operation].servers[0].url,
        "https://files.example/u"
    );
    let (_, found) = matched(&spec, "GET", "https://api.example/v1/books");
    assert!(found.host_matched);
}

#[test]
fn swagger_base_path_and_schemes() {
    let spec = swagger();
    for url in [
        "https://api.bookshelf.example/v0/catalog/books/b-1",
        "http://api.bookshelf.example/v0/catalog/books/b-1",
    ] {
        let (id, found) = matched(&spec, "GET", url);
        assert_eq!(id, "getBook", "{url}");
        assert!(found.host_matched, "{url}");
    }
    let (id, found) = matched(&spec, "GET", "http://localhost:8080/v0/catalog/books");
    assert_eq!(id, "listBooks");
    assert!(!found.host_matched);
    assert_eq!(
        op_id(&spec, "POST", "localhost:8080/catalog/books"),
        "addBook"
    );
}

#[test]
fn unexpanded_server_variables_match_any_segment() {
    let spec = inline(
        "openapi: 3.0.3\nservers:\n  - url: https://{tenant}.example/{version}\npaths:\n  /me:\n    get: {operationId: me}\n",
    );
    let (id, found) = matched(&spec, "GET", "https://acme.example/v7/me");
    assert_eq!(id, "me");
    assert!(
        !found.host_matched,
        "a host with an unknown variable never matches"
    );
    assert_eq!(
        found.server.as_deref(),
        Some("https://{tenant}.example/{version}")
    );
}

#[test]
fn whole_path_is_tried_when_the_stripped_path_matches_nothing() {
    let spec = inline(
        "openapi: 3.0.3\nservers:\n  - url: /v1\npaths:\n  /v1/health:\n    get: {operationId: health}\n  /books:\n    get: {operationId: books}\n",
    );
    let (id, found) = matched(&spec, "GET", "https://any.example/v1/health");
    assert_eq!(id, "health");
    assert_eq!(found.server, None);
    let (id, found) = matched(&spec, "GET", "https://any.example/v1/books");
    assert_eq!(id, "books");
    assert_eq!(found.server.as_deref(), Some("/v1"));
}

#[test]
fn relative_server_without_leading_slash_is_a_path() {
    let spec = inline(
        "openapi: 3.0.3\nservers:\n  - url: v1\npaths:\n  /books:\n    get: {operationId: books}\n",
    );
    let (id, found) = matched(&spec, "GET", "https://any.example/v1/books");
    assert_eq!(id, "books");
    assert_eq!(found.server.as_deref(), Some("v1"));
}
