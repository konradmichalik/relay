//! The run's network settings reach every request; directives still win.

#[path = "runner_support/mod.rs"]
mod support;

use std::time::Duration;

use relay_core::RequestOptions;
use relay_core::runner::RunOptions;
use support::{error_kind, run, start_echo, write};

#[tokio::test]
async fn the_run_redirect_limit_applies_unless_the_request_turns_redirects_off() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "api.http",
        concat!(
            "GET {{host}}/a?__status=302&__header=Location:/b\n\n",
            "###\n# @no-redirect\nGET {{host}}/a?__status=302&__header=Location:/b\n",
        ),
    );
    let options = RunOptions {
        request_defaults: RequestOptions {
            max_redirects: 0,
            read_timeout: Duration::from_secs(5),
            ..RequestOptions::default()
        },
        ..support::options(temp.path(), &host)
    };

    let summary = run(options, &[file]).await.expect("run");

    assert_eq!(
        error_kind(&summary, 0),
        Some("transport.too_many_redirects")
    );
    assert_eq!(error_kind(&summary, 1), None);
}
