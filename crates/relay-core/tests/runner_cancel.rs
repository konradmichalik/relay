//! A cancel token stops the run between requests; what ran is kept.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::engine::{CookieJar, Engine, HttpEngine, TransportError};
use relay_core::exchange::{ResolvedRequest, Response};
use relay_core::report::to_json;
use relay_core::runner::{CancelToken, Runner};
use support::{recorded, start_echo, write};

const THREE: &str =
    "### One\nGET {{host}}/one\n\n### Two\nGET {{host}}/two\n\n### Three\nGET {{host}}/three\n";

/// Cancels the token once the first request was sent, like a Ctrl+C during that request.
struct CancelAfterFirst {
    inner: HttpEngine,
    token: CancelToken,
}

impl Engine for CancelAfterFirst {
    async fn send(&self, request: &ResolvedRequest) -> Result<Response, TransportError> {
        let response = self.inner.send(request).await;
        self.token.cancel();
        response
    }

    async fn send_with_jar(
        &self,
        request: &ResolvedRequest,
        jar: &mut CookieJar,
    ) -> Result<Response, TransportError> {
        let response = self.inner.send_with_jar(request, jar).await;
        self.token.cancel();
        response
    }
}

#[tokio::test]
async fn a_token_cancelled_before_the_run_sends_nothing() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", THREE);
    let options = support::options(temp.path(), &host);
    options.cancel.cancel();

    let summary = support::run(options, &[file]).await.expect("run");

    assert!(summary.results.is_empty());
    assert!(summary.cancelled);
    assert_eq!(summary.not_run, 3);
    assert_eq!(recorded(&host).await, 0);
}

#[tokio::test]
async fn cancelling_during_a_request_finishes_it_and_skips_the_rest() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = write(temp.path(), "a.http", THREE);
    let second = write(temp.path(), "b.http", "GET {{host}}/four\n");
    let options = support::options(temp.path(), &host);
    let engine = CancelAfterFirst {
        inner: HttpEngine::new().expect("engine"),
        token: options.cancel.clone(),
    };

    let summary = Runner::new(engine, options)
        .run(&[first, second])
        .await
        .expect("run");

    assert_eq!(summary.results.len(), 1);
    assert_eq!(
        summary.results[0].response.as_ref().map(|r| r.status),
        Some(200)
    );
    assert!(summary.cancelled);
    assert_eq!(summary.not_run, 3);
    assert_eq!(recorded(&host).await, 1);
    let report = to_json(&summary);
    assert_eq!(report["run"]["exitCode"], 130);
    assert_eq!(report["run"]["status"], "failed");
}

#[tokio::test]
async fn an_untouched_token_runs_everything() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", THREE);

    let summary = support::run(support::options(temp.path(), &host), &[file])
        .await
        .expect("run");

    assert_eq!(summary.results.len(), 3);
    assert!(!summary.cancelled);
    assert_eq!(summary.not_run, 0);
}
