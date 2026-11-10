//! A planned run exposes its writing requests before anything is sent.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::engine::HttpEngine;
use relay_core::runner::Runner;
use support::{recorded, start_echo, write};

#[tokio::test]
async fn plan_lists_writing_methods_and_sends_nothing() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = write(
        temp.path(),
        "a.http",
        "GET {{host}}/a\n\n###\nPOST {{host}}/b\n\n###\nDELETE {{host}}/c\n",
    );
    let second = write(
        temp.path(),
        "b.http",
        "PATCH {{host}}/d\n\n###\nHEAD {{host}}/e\n",
    );
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        support::options(temp.path(), &host),
    );

    let plan = runner.plan(&[first, second]).expect("plan");

    assert_eq!(plan.writing_methods(), ["POST", "DELETE", "PATCH"]);
    assert_eq!(recorded(&host).await, 0);
    let summary = runner.execute(plan).await;
    assert_eq!(summary.results.len(), 5);
    assert_eq!(recorded(&host).await, 5);
}
