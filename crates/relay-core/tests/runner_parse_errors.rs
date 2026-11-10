//! Parse diagnostics reach the summary and the exit code.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::report::exit_code;
use support::{error_kind, options, recorded, run, start_echo, write};

#[tokio::test]
async fn block_without_request_line_is_reported() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "orphan.http",
        "### First\n# @name orphan\n\n### Second\nGET {{host}}/ok\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert_eq!(summary.results.len(), 2, "{summary:#?}");
    let orphan = &summary.results[0];
    assert_eq!(orphan.id, "orphan.http#line:1");
    assert_eq!(orphan.line, 1);
    assert_eq!(orphan.request, None);
    assert_eq!(error_kind(&summary, 0), Some("parse.missing_request_line"));
    assert_eq!(error_kind(&summary, 1), None);
    assert_eq!(exit_code(&summary), 3);
    assert_eq!(recorded(&host).await, 1);
}

#[tokio::test]
async fn invalid_request_reports_its_parse_diagnostic() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "invalid.http",
        "### Broken\nGET {{host}}/x\nNot a header\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    let [broken] = summary.results.as_slice() else {
        panic!("expected one result: {summary:#?}");
    };
    assert_eq!(broken.id, "invalid.http#Broken");
    let error = broken.error.as_ref().expect("parse error");
    assert_eq!(error.kind, "parse.header_missing_colon");
    assert!(error.message.starts_with("line 3: "), "{}", error.message);
    assert_eq!(exit_code(&summary), 3);
    assert_eq!(recorded(&host).await, 0);
}
