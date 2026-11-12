//! Pre-send hints from the spec (`relay check --spec`): shown, never blocking.

use std::path::Path;

use relay_core::resolve::{ResolveContext, resolve};
use relay_core::spec::{LoadOptions, Spec, load_file, request_hints};
use relay_core::syntax::parse_file;
use relay_core::{Diagnostic, Severity};

fn bookshelf() -> Spec {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
    load_file(
        &root.join("bookshelf/openapi.yaml"),
        &LoadOptions::new(&root),
    )
    .unwrap()
}

fn hints(http: &str) -> Vec<Diagnostic> {
    let spec = bookshelf();
    let dir = tempfile::tempdir().expect("dir");
    let parsed = parse_file(&dir.path().join("api.http"), http);
    let ctx = ResolveContext::new(dir.path().to_path_buf());
    parsed
        .requests
        .iter()
        .flat_map(|request| {
            let resolved = resolve(&parsed, request, &ctx).expect("resolves");
            request_hints(&spec, request, &resolved.request)
        })
        .collect()
}

fn lines(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|d| format!("{}:{} {}", d.span.start.line, d.kind.code(), d.message))
        .collect()
}

#[test]
fn requests_that_follow_the_spec_get_no_hints() {
    let found = hints(
        "GET http://localhost:8787/catalog/search?q=dune\n\n###\nPOST http://localhost:8787/auth/login\nContent-Type: application/json\n\n{\"user\": \"a\", \"password\": \"b\"}\n",
    );
    assert_eq!(lines(&found), Vec::<String>::new());
}

#[test]
fn unknown_endpoints_are_named_with_the_documented_methods() {
    let found = hints(
        "PATCH http://localhost:8787/catalog/books\n\n###\nGET http://localhost:8787/nowhere\n",
    );
    assert_eq!(
        lines(&found),
        [
            "1:spec.unknown_endpoint PATCH /catalog/books is not in the spec (documented: GET)",
            "4:spec.unknown_endpoint GET /nowhere is not in the spec",
        ]
    );
    assert!(found.iter().all(|d| d.severity == Severity::Warning));
}

#[test]
fn missing_required_parameters_are_hints() {
    let found = hints(
        "GET http://localhost:8787/catalog/search\n\n###\nGET http://localhost:8787/auth/session\n",
    );
    assert_eq!(
        lines(&found),
        [
            "1:spec.missing_parameter query parameter `q` is required by GET /catalog/search",
            "4:spec.missing_parameter header `Authorization` is required by GET /auth/session",
        ]
    );
}

#[test]
fn missing_required_body_fields_and_bodies_are_hints() {
    let found = hints(
        "POST http://localhost:8787/auth/login\nContent-Type: application/json\n\n{\"user\": \"a\"}\n\n###\nPOST http://localhost:8787/auth/login\n",
    );
    assert_eq!(
        lines(&found),
        [
            "4:spec.missing_body_field body field `password` is required by POST /auth/login",
            "7:spec.missing_body POST /auth/login requires a request body",
        ]
    );
}
