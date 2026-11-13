//! Schema checks during a run: advisory by default, failures with `spec_strict`.

#[path = "runner_support/mod.rs"]
mod support;

use std::path::Path;
use std::sync::Arc;

use relay_core::report::{CheckStatus, RunSummary, exit_code, to_json, to_junit};
use relay_core::runner::RunOptions;
use relay_core::spec::{LoadOptions, SchemaOutcome, Spec, load_file};
use support::{run, start_echo, write};

fn bookshelf() -> Arc<Spec> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
    Arc::new(
        load_file(
            &root.join("bookshelf/openapi.yaml"),
            &LoadOptions::new(&root),
        )
        .unwrap(),
    )
}

/// `GET /catalog/books/b-1` answered by the echo server with `body` and `status`.
fn book_request(body: &str, status: u16) -> String {
    let encoded: String = body
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => (b as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect();
    format!("### Book\nGET {{{{host}}}}/catalog/books/b-1?__status={status}&__body={encoded}\n")
}

async fn run_with(http: &str, configure: impl FnOnce(&mut RunOptions)) -> RunSummary {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", http);
    let mut options = support::options(temp.path(), &host);
    configure(&mut options);
    run(options, &[file]).await.expect("run")
}

const BAD_BOOK: &str = r#"{"id":"b-1","title":42}"#;

#[tokio::test]
async fn deviations_are_warnings_by_default() {
    let summary = run_with(&book_request(BAD_BOOK, 200), |o| o.spec = Some(bookshelf())).await;

    let schema = summary.results[0].schema.as_ref().expect("schema check");
    assert_eq!(schema.outcome, SchemaOutcome::Deviates);
    assert_eq!(
        schema.deviations[0].message(),
        "title: expected string, got integer 42"
    );
    assert!(summary.results[0].checks.is_empty());
    assert_eq!(exit_code(&summary), 0);
}

#[tokio::test]
async fn strict_runs_fail_on_deviations() {
    let summary = run_with(&book_request(BAD_BOOK, 200), |o| {
        o.spec = Some(bookshelf());
        o.spec_strict = true;
    })
    .await;

    let check = &summary.results[0].checks[0];
    assert_eq!(check.name, "Response matches the spec");
    assert_eq!(check.status, CheckStatus::Failed);
    assert_eq!(
        check.message.as_deref(),
        Some("1 schema deviation: title: expected string, got integer 42")
    );
    assert_eq!(exit_code(&summary), 1);
}

#[tokio::test]
async fn strict_runs_fail_on_undocumented_status_codes() {
    let http = "GET {{host}}/catalog/books?__status=500\n";
    let advisory = run_with(http, |o| o.spec = Some(bookshelf())).await;
    let strict = run_with(http, |o| {
        o.spec = Some(bookshelf());
        o.spec_strict = true;
    })
    .await;

    let outcome = advisory.results[0].schema.as_ref().map(|s| s.outcome);
    assert_eq!(outcome, Some(SchemaOutcome::UndocumentedStatus));
    assert_eq!((exit_code(&advisory), exit_code(&strict)), (0, 1));
}

#[tokio::test]
async fn strict_runs_pass_matching_responses_and_requests_outside_the_spec() {
    let http = format!(
        "{}\n### Elsewhere\nGET {{{{host}}}}/not/documented\n",
        book_request(r#"{"id":"b-1","title":"Dune"}"#, 200)
    );
    let summary = run_with(&http, |o| {
        o.spec = Some(bookshelf());
        o.spec_strict = true;
    })
    .await;

    let outcomes: Vec<_> = summary
        .results
        .iter()
        .map(|r| r.schema.as_ref().map(|s| s.outcome))
        .collect();
    assert_eq!(
        outcomes,
        [Some(SchemaOutcome::Matches), Some(SchemaOutcome::NotInSpec)]
    );
    assert_eq!(exit_code(&summary), 0);
}

#[tokio::test]
async fn without_a_spec_nothing_is_checked() {
    let summary = run_with(&book_request(BAD_BOOK, 200), |_| {}).await;

    assert!(summary.results[0].schema.is_none());
    assert!(to_json(&summary)["results"][0]["schema"].is_null());
}

#[tokio::test]
async fn the_json_report_carries_the_schema_object() {
    let summary = run_with(&book_request(BAD_BOOK, 200), |o| o.spec = Some(bookshelf())).await;
    let report = to_json(&summary);
    let schema = &report["results"][0]["schema"];

    assert_eq!(report["schemaVersion"], 1);
    assert_eq!(schema["status"], "deviates");
    assert_eq!(
        schema["matchedOperation"],
        serde_json::json!({ "method": "GET", "path": "/catalog/books/{bookId}", "operationId": "getBook" })
    );
    assert_eq!(schema["response"], "200");
    assert_eq!(schema["schemaName"], "Book");
    assert_eq!(schema["mediaType"], "application/json");
    assert_eq!(
        schema["deviations"][0],
        serde_json::json!({
            "path": "title",
            "pointer": "/title",
            "keyword": "type",
            "expected": "string",
            "actual": "integer 42",
            "message": "title: expected string, got integer 42"
        })
    );
    assert_eq!(schema["moreDeviations"], 0);
    assert!(schema["note"].is_null());
}

#[tokio::test]
async fn junit_lists_advisory_findings_in_system_out_and_strict_ones_as_failures() {
    let http = book_request(BAD_BOOK, 200);
    let advisory = to_junit(&run_with(&http, |o| o.spec = Some(bookshelf())).await);
    let strict = to_junit(
        &run_with(&http, |o| {
            o.spec = Some(bookshelf());
            o.spec_strict = true;
        })
        .await,
    );

    assert!(advisory.contains("failures=\"0\""), "{advisory}");
    assert!(
        advisory.contains("<system-out>GET /catalog/books/{bookId} 200 Book: 1 schema deviation: title: expected string, got integer 42</system-out>"),
        "{advisory}"
    );
    assert!(strict.contains("failures=\"1\""), "{strict}");
    assert!(
        strict.contains("name=\"Response matches the spec\""),
        "{strict}"
    );
}

#[tokio::test]
async fn a_private_value_the_body_echoes_is_masked_before_the_preview_is_cut() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let secret = format!("s3cr3t-{}", "k".repeat(60));
    let private = write(
        temp.path(),
        "http-client.private.env.json",
        &format!(r#"{{"local": {{"secret": "{secret}"}}}}"#),
    );
    let body =
        "%7B%22id%22%3A%22b-1%22%2C%22title%22%3A%22Dune%22%2C%22genres%22%3A%22{{secret}}%22%7D";
    let http = write(
        temp.path(),
        "api.http",
        &format!("### Book\nGET {{{{host}}}}/catalog/books/b-1?__status=200&__body={body}\n"),
    );
    let mut options = support::options(temp.path(), &host);
    options.private_env_file = Some(private);
    options.spec = Some(bookshelf());

    let summary = run(options, &[http]).await.expect("run");

    let schema = summary.results[0].schema.as_ref().expect("schema check");
    assert_eq!(schema.outcome, SchemaOutcome::Deviates);
    let message = schema.deviations[0].message();
    assert!(
        message.starts_with("genres: expected array<Genre>, got string"),
        "{message}"
    );
    let json = to_json(&summary).to_string();
    for part in ["s3cr3t", "kkkkkkkk"] {
        assert!(!json.contains(part), "{part} leaked: {json}");
    }
}
