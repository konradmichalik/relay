//! With capture on, results carry the headers and bodies as sent and received, masked.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::report::RunSummary;
use relay_core::runner::{Capture, LOG_BODY_LIMIT, RunOptions};
use support::{run, start_echo, write};

async fn run_one(http: &str, capture: Capture) -> RunSummary {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", http);
    let options = RunOptions {
        capture,
        ..support::options(temp.path(), &host)
    };
    let mut options = options;
    options
        .cli_private_variables
        .insert("token".to_owned(), "SUPERSECRET".to_owned());
    run(options, &[file]).await.expect("run")
}

const POST: &str =
    "POST {{host}}/echo\nX-Token: {{token}}\nContent-Type: text/plain\n\nbody with {{token}}\n";

#[tokio::test]
async fn nothing_is_captured_by_default() {
    let summary = run_one(POST, Capture::None).await;

    assert_eq!(summary.results[0].exchange, None);
}

#[tokio::test]
async fn headers_are_captured_without_bodies() {
    let summary = run_one(POST, Capture::Headers).await;
    let exchange = summary.results[0].exchange.as_ref().expect("exchange");

    assert!(
        exchange
            .request_headers
            .contains(&("X-Token".to_owned(), "***".to_owned())),
        "{:?}",
        exchange.request_headers
    );
    assert!(
        exchange
            .response_headers
            .iter()
            .any(|(name, _)| name == "content-type")
    );
    assert_eq!(exchange.request_body, None);
    assert_eq!(exchange.response_body, None);
}

#[tokio::test]
async fn bodies_are_captured_and_masked() {
    let summary = run_one(POST, Capture::Bodies).await;
    let exchange = summary.results[0].exchange.as_ref().expect("exchange");

    let sent = exchange.request_body.as_ref().expect("request body");
    assert_eq!(sent.text.as_deref(), Some("body with ***"));
    let received = exchange.response_body.as_ref().expect("response body");
    let text = received.text.as_deref().expect("text");
    assert!(text.contains("body with ***"), "{text}");
    assert!(!text.contains("SUPERSECRET"), "{text}");
}

#[tokio::test]
async fn large_bodies_are_cut_at_the_limit() {
    let big = "x".repeat(LOG_BODY_LIMIT + 10);
    let summary = run_one(
        &format!("POST {{{{host}}}}/echo\nContent-Type: text/plain\n\n{big}\n"),
        Capture::Bodies,
    )
    .await;
    let exchange = summary.results[0].exchange.as_ref().expect("exchange");

    let sent = exchange.request_body.as_ref().expect("request body");
    assert_eq!(sent.size_bytes, LOG_BODY_LIMIT + 10);
    assert!(sent.truncated);
    assert_eq!(sent.text.as_ref().map(String::len), Some(LOG_BODY_LIMIT));
}
