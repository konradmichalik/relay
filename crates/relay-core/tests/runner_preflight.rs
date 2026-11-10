//! Usage errors are found before any request is sent.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::runner::RunOptions;
use support::{recorded, run, start_echo, write};

#[tokio::test]
async fn missing_environment_in_a_later_file_sends_nothing() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    write(
        &root,
        "a/http-client.env.json",
        &format!(r#"{{"local": {{"host": "{host}"}}}}"#),
    );
    let first = write(&root, "a/first.http", "GET {{host}}/first\n");
    let second = write(&root, "b/second.http", "GET {{host}}/second\n");
    let options = RunOptions {
        environment: Some("local".to_owned()),
        ..RunOptions::new(root.clone())
    };

    let error = run(options, &[first, second])
        .await
        .expect_err("the second file has no `local` environment");

    assert!(error.kind().starts_with("usage."), "{error}");
    assert_eq!(recorded(&host).await, 0);
}

#[tokio::test]
async fn unreadable_later_file_sends_nothing() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = write(temp.path(), "first.http", "GET {{host}}/first\n");
    let missing = temp.path().join("missing.http");

    let error = run(support::options(temp.path(), &host), &[first, missing])
        .await
        .expect_err("the second file does not exist");

    assert_eq!(error.kind(), "usage.unreadable_file");
    assert_eq!(recorded(&host).await, 0);
}
