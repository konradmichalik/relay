//! Which operations have requests (`relay spec coverage`, concept §7.4 "Generate").

use std::path::Path;

use relay_core::resolve::ResolveContext;
use relay_core::spec::{
    Coverage, CoverageRequest, LoadOptions, Spec, coverage, coverage_requests, load_file,
    template_url,
};
use relay_core::syntax::parse_file;

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn bookshelf() -> Spec {
    let root = fixtures().join("spec");
    load_file(
        &root.join("bookshelf/openapi.yaml"),
        &LoadOptions::new(&root),
    )
    .unwrap()
}

fn project(files: &[&str]) -> Vec<CoverageRequest> {
    let dir = fixtures().join("project");
    let ctx = ResolveContext::new(dir.clone());
    files
        .iter()
        .flat_map(|name| {
            let path = dir.join(name);
            let parsed = parse_file(&path, &std::fs::read_to_string(&path).unwrap());
            coverage_requests(&parsed, name, &ctx)
        })
        .collect()
}

fn covered_paths(spec: &Spec, result: &Coverage) -> Vec<String> {
    result
        .operations
        .iter()
        .filter(|op| !op.requests.is_empty())
        .map(|op| spec.operations[op.operation].label())
        .collect()
}

#[test]
fn unresolved_variables_become_placeholders() {
    assert_eq!(
        template_url("{{host}}/catalog/books/{{bookId}}?x=1"),
        "/catalog/books/x?x=1"
    );
    assert_eq!(
        template_url("https://{{region}}.example/v1/{{id}}"),
        "https://x.example/v1/x"
    );
    assert_eq!(template_url("/plain"), "/plain");
}

#[test]
fn coverage_counts_operations_with_requests() {
    let spec = bookshelf();
    let result = coverage(&spec, project(&["catalog.http"]));

    assert_eq!((result.covered(), result.total()), (6, 18));
    assert_eq!(
        covered_paths(&spec, &result),
        [
            "GET /catalog/books · List books",
            "GET /catalog/books/{bookId} · Get a book",
            "GET /catalog/books/{bookId}/cover · Book cover",
            "GET /catalog/authors",
            "GET /catalog/authors/{authorId}",
            "GET /catalog/search",
        ]
    );
    let books = &result.operations[3];
    assert_eq!(
        books.requests.iter().map(|r| r.line).collect::<Vec<_>>(),
        [9, 18, 28]
    );
    let outside: Vec<_> = result.not_in_spec.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(outside, ["/catalog", "/catalog/genres"]);
}

#[test]
fn the_whole_project_covers_every_operation() {
    let spec = bookshelf();
    let files = ["auth.http", "catalog.http", "loans.http", "shelves.http"];
    let result = coverage(&spec, project(&files));

    assert_eq!((result.covered(), result.total()), (18, 18));
    assert_eq!(result.not_in_spec.len(), 8);
}

#[test]
fn the_json_document_lists_operations_and_requests() {
    let spec = bookshelf();
    let result = coverage(&spec, project(&["catalog.http"]));
    let json = result.to_json(&spec, "fixtures/spec/bookshelf/openapi.yaml");

    assert_eq!(json["schemaVersion"], 1);
    assert_eq!(
        json["counts"],
        serde_json::json!({ "operations": 18, "covered": 6, "requests": 10, "notInSpec": 2 })
    );
    assert_eq!(json["spec"]["file"], "fixtures/spec/bookshelf/openapi.yaml");
    assert_eq!(json["spec"]["title"], "Bookshelf API");
    let first = &json["operations"][0];
    assert_eq!(first["method"], "GET");
    assert_eq!(first["path"], "/health");
    assert_eq!(first["operationId"], "getHealth");
    assert_eq!(first["requests"], serde_json::json!([]));
    assert_eq!(
        json["operations"][3]["requests"][0],
        serde_json::json!({ "id": "catalog.http#List books", "file": "catalog.http", "line": 9 })
    );
    assert_eq!(json["notInSpec"][0]["method"], "GET");
}
