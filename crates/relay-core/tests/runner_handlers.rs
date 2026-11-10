//! Response handler files are checked before the request is sent.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::report::CheckStatus;
use support::{error_kind, options, recorded, run, start_echo, write};

const HANDLER: &str = "client.test(\"ok\", () => client.assert(response.status === 200));\n";
const REQUEST: &str = "### Outside\nGET {{host}}/x\n\n> ../outside.js\n";

#[tokio::test]
async fn handler_outside_the_workspace_fails_before_sending() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    write(temp.path(), "outside.js", HANDLER);
    let workspace = temp.path().join("ws");
    let http = write(&workspace, "outside.http", REQUEST);

    let summary = run(options(&workspace, &host), &[http]).await.expect("run");

    assert_eq!(
        error_kind(&summary, 0),
        Some("resolve.path_outside_workspace")
    );
    assert_eq!(summary.results[0].response, None);
    assert_eq!(recorded(&host).await, 0);
}

#[tokio::test]
async fn handler_outside_the_workspace_runs_when_allowed() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    write(temp.path(), "outside.js", HANDLER);
    let workspace = temp.path().join("ws");
    let http = write(&workspace, "outside.http", REQUEST);
    let mut options = options(&workspace, &host);
    options.allow_outside_workspace = true;

    let summary = run(options, &[http]).await.expect("run");

    assert_eq!(error_kind(&summary, 0), None, "{summary:#?}");
    assert_eq!(summary.results[0].checks[0].status, CheckStatus::Passed);
    assert_eq!(recorded(&host).await, 1);
}

#[tokio::test]
async fn missing_handler_file_fails_before_sending() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(temp.path(), "missing.http", "GET {{host}}/x\n\n> nope.js\n");

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert_eq!(error_kind(&summary, 0), Some("resolve.missing_file"));
    assert_eq!(recorded(&host).await, 0);
}
