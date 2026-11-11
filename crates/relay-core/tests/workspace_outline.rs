//! Per-file outline for the sidebar and editor.

use std::path::Path;

use relay_core::RequestStatus;
use relay_core::workspace::{outline, read_outline};

const FILE: &str = "\
### Login
POST http://localhost/auth/login
Content-Type: application/json

{\"user\": \"a\"}

###
GET http://localhost/pages
    ?page=2

### Broken
GET http://localhost/x
{% not closed
";

#[test]
fn lists_every_request_with_name_method_url_line_and_span() {
    let outline = outline(Path::new("api.http"), FILE);

    assert_eq!(outline.request_count, 3);
    let rows: Vec<_> = outline
        .requests
        .iter()
        .map(|r| {
            (
                r.index,
                r.key.as_str(),
                r.name.as_deref(),
                r.method.as_str(),
                r.url.as_str(),
                r.line,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                1,
                "Login",
                Some("Login"),
                "POST",
                "http://localhost/auth/login",
                2
            ),
            (2, "#2", None, "GET", "http://localhost/pages?page=2", 8),
            (3, "Broken", Some("Broken"), "GET", "http://localhost/x", 12),
        ]
    );
    let first = &outline.requests[0];
    assert_eq!(first.span.start, 0);
    assert_eq!(
        &FILE[first.span.start..first.span.end].lines().next(),
        &Some("### Login")
    );
    assert_eq!(outline.requests[1].span.start, first.span.end);
}

#[test]
fn counts_diagnostics_and_marks_invalid_requests() {
    let outline = outline(Path::new("api.http"), FILE);

    assert!(outline.diagnostic_count >= 1);
    assert_eq!(outline.requests[0].status, RequestStatus::Ready);
    assert_eq!(outline.requests[2].status, RequestStatus::Invalid);
}

#[test]
fn an_empty_file_has_no_requests() {
    let outline = outline(Path::new("empty.http"), "");

    assert_eq!(outline.request_count, 0);
    assert_eq!(outline.diagnostic_count, 0);
    assert!(outline.requests.is_empty());
}

#[test]
fn read_outline_reads_the_file_from_disk() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = temp.path().join("a.http");
    std::fs::write(&path, FILE).expect("write");

    let outline = read_outline(&path).expect("read");

    assert_eq!(outline.path, path);
    assert_eq!(outline.request_count, 3);
    assert!(read_outline(&temp.path().join("missing.http")).is_err());
}

#[test]
fn outline_serializes_in_camel_case() {
    let json = serde_json::to_value(outline(Path::new("api.http"), FILE)).expect("serialize");

    assert_eq!(json["requestCount"], 3);
    assert!(json["diagnosticCount"].is_number());
    let first = &json["requests"][0];
    assert_eq!(first["index"], 1);
    assert_eq!(first["method"], "POST");
    assert_eq!(first["status"], "ready");
    assert_eq!(first["span"]["start"], 0);
    assert!(json["requests"][1]["name"].is_null());
}

#[test]
fn diagnostics_carry_kind_line_span_and_severity() {
    let outline = outline(Path::new("api.http"), FILE);

    let json = serde_json::to_value(&outline).expect("serialize");
    let first = &json["diagnostics"][0];
    assert_eq!(first["kind"], "parse.header_missing_colon");
    assert_eq!(first["severity"], "error");
    assert_eq!(first["line"], 13);
    assert!(first["span"]["end"].as_u64() > first["span"]["start"].as_u64());
    assert_eq!(outline.diagnostics.len(), outline.diagnostic_count);
}
