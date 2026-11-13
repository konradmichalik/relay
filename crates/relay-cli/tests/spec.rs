//! `--spec`, `--spec-strict` and `relay spec coverage` (concept §7.5).

#[path = "support/mod.rs"]
mod support;

use std::path::Path;

use serde_json::Value;
use support::{Workspace, stdout};

const BAD_BOOK: &str = "%7B%22id%22%3A%22b-1%22%2C%22title%22%3A42%7D";
const GOOD_BOOK: &str = "%7B%22id%22%3A%22b-1%22%2C%22title%22%3A%22Dune%22%7D";

/// A workspace with the bookshelf spec next to `api.http`.
fn workspace(http: &str) -> Workspace {
    let workspace = Workspace::new(http);
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec/bookshelf");
    std::fs::create_dir(workspace.path().join("schemas")).expect("schemas dir");
    for file in ["openapi.yaml", "schemas/book.yaml"] {
        std::fs::copy(fixtures.join(file), workspace.path().join(file)).expect("copy spec");
    }
    workspace
}

fn book(body: &str) -> String {
    format!("### Book\nGET {{{{host}}}}/catalog/books/b-1?__body={body}\n")
}

fn json(out: &std::process::Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("json on stdout")
}

#[test]
fn deviations_are_warnings_without_strict() {
    let ws = workspace(&book(BAD_BOOK));
    let out = ws.relay(&[
        "run",
        "api.http",
        "-e",
        "local",
        "--spec",
        "openapi.yaml",
        "--color",
        "never",
    ]);
    let text = stdout(&out);

    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.contains("⚠ schema: 1 schema deviation (GET /catalog/books/{bookId} 200 Book)"),
        "{text}"
    );
    assert!(
        text.contains("        title: expected string, got integer 42"),
        "{text}"
    );
    assert!(text.contains("· 1 schema finding"), "{text}");
}

#[test]
fn strict_runs_exit_1_on_deviations_and_pass_matching_responses() {
    let bad = workspace(&book(BAD_BOOK));
    let good = workspace(&book(GOOD_BOOK));
    let args = [
        "run",
        "api.http",
        "-e",
        "local",
        "--spec",
        "openapi.yaml",
        "--spec-strict",
    ];

    let failed = bad.relay(&args);
    let passed = good.relay(&args);

    assert_eq!(failed.status.code(), Some(1), "{}", stdout(&failed));
    assert!(stdout(&failed).contains("“Response matches the spec” failed: 1 schema deviation"));
    assert_eq!(passed.status.code(), Some(0), "{}", stdout(&passed));
}

#[test]
fn spec_strict_needs_a_spec() {
    let ws = workspace(&book(GOOD_BOOK));
    let out = ws.relay(&["run", "api.http", "-e", "local", "--spec-strict"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn the_json_report_carries_the_schema_object_only_with_a_spec() {
    let ws = workspace(&book(BAD_BOOK));
    let with = json(&ws.relay(&[
        "run",
        "api.http",
        "-e",
        "local",
        "--json",
        "--spec",
        "openapi.yaml",
    ]));
    let without = json(&ws.relay(&["run", "api.http", "-e", "local", "--json"]));

    let schema = &with["results"][0]["schema"];
    assert_eq!(schema["status"], "deviates");
    assert_eq!(schema["matchedOperation"]["operationId"], "getBook");
    assert_eq!(schema["deviations"][0]["path"], "title");
    assert!(
        without["results"][0]["schema"].is_null(),
        "a spec in the folder is not used"
    );
}

#[test]
fn junit_reports_advisory_findings_as_system_out() {
    let ws = workspace(&book(BAD_BOOK));
    let out = ws.relay(&[
        "run",
        "api.http",
        "-e",
        "local",
        "--spec",
        "openapi.yaml",
        "--report",
        "junit",
        "--report-dir",
        "out",
    ]);
    let xml = std::fs::read_to_string(ws.path().join("out/report.xml")).expect("report");

    assert_eq!(out.status.code(), Some(0));
    assert!(
        xml.contains("<system-out>GET /catalog/books/{bookId} 200 Book: 1 schema deviation"),
        "{xml}"
    );
}

#[test]
fn a_spec_that_cannot_be_read_is_a_usage_error() {
    let ws = workspace(&book(GOOD_BOOK));
    std::fs::write(ws.path().join("broken.yaml"), "openapi: [").expect("write");
    let out = ws.relay(&["run", "api.http", "-e", "local", "--spec", "broken.yaml"]);

    assert_eq!(out.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage.invalid_spec"));
}

#[test]
fn check_with_a_spec_warns_about_unknown_endpoints_and_missing_fields() {
    let ws = workspace(
        "GET {{host}}/catalog/genres\n\n###\nGET {{host}}/catalog/search\n\n###\nPOST {{host}}/auth/login\nContent-Type: application/json\n\n{\"user\": \"a\"}\n",
    );
    let out = ws.relay(&[
        "check",
        "api.http",
        "-e",
        "local",
        "--spec",
        "openapi.yaml",
        "--color",
        "never",
    ]);
    let text = stdout(&out);

    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.contains(
            "api.http:1 warning spec.unknown_endpoint GET /catalog/genres is not in the spec"
        ),
        "{text}"
    );
    assert!(
        text.contains("api.http:4 warning spec.missing_parameter query parameter `q` is required by GET /catalog/search"),
        "{text}"
    );
    assert!(
        text.contains("api.http:10 warning spec.missing_body_field body field `password` is required by POST /auth/login"),
        "{text}"
    );
    assert!(
        text.ends_with("3 requests, 0 errors, 3 warnings\n"),
        "{text}"
    );
}

#[test]
fn coverage_finds_the_spec_and_counts_operations() {
    let ws = workspace(
        "GET {{host}}/catalog/books\n\n###\nGET {{host}}/catalog/books/{{id}}\n\n###\nGET {{host}}/catalog/genres\n",
    );
    let human = ws.relay(&["spec", "coverage", "--color", "never"]);
    let text = stdout(&human);
    let report = json(&ws.relay(&["spec", "coverage", "--json"]));

    assert_eq!(human.status.code(), Some(0), "{text}");
    assert!(
        text.starts_with("Bookshelf API  2 of 18 operations have requests\n"),
        "{text}"
    );
    assert!(
        text.contains("  ✓ GET /catalog/books  api.http:1\n"),
        "{text}"
    );
    assert!(text.contains("  · GET /health\n"), "{text}");
    assert!(
        text.contains("Not in spec\n  GET /catalog/genres  api.http:7\n"),
        "{text}"
    );
    assert_eq!(report["counts"]["covered"], 2);
    assert_eq!(report["counts"]["operations"], 18);
}

#[test]
fn coverage_without_a_unique_spec_is_a_usage_error() {
    let ws = workspace("GET {{host}}/health\n");
    std::fs::copy(
        ws.path().join("openapi.yaml"),
        ws.path().join("other.openapi.yaml"),
    )
    .expect("copy");
    let out = ws.relay(&["spec", "coverage"]);

    assert_eq!(out.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage.ambiguous_spec"));
}

#[cfg(unix)]
#[test]
fn coverage_skips_a_found_spec_that_links_outside_the_workspace() {
    let ws = Workspace::new("GET {{host}}/health\n");
    let outside = tempfile::tempdir().expect("outside");
    std::fs::write(
        outside.path().join("openapi.yaml"),
        "openapi: 3.1.0\ninfo: {title: Outside, version: '1'}\npaths: {}\n",
    )
    .expect("spec");
    std::os::unix::fs::symlink(
        outside.path().join("openapi.yaml"),
        ws.path().join("openapi.yaml"),
    )
    .expect("symlink");

    let refused = ws.relay(&["spec", "coverage"]);
    let allowed = ws.relay(&["spec", "coverage", "--allow-outside-workspace"]);

    assert_eq!(refused.status.code(), Some(64));
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("--allow-outside-workspace"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert_eq!(allowed.status.code(), Some(0), "{}", stdout(&allowed));
}
