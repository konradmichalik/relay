//! A plan restricted to result ids runs only those, in plan order (the app's "re-run failed").

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::engine::HttpEngine;
use relay_core::runner::{RunEvent, Runner};
use support::{recorded, start_echo, write};

const THREE: &str =
    "### One\nGET {{host}}/one\n\n### Two\nGET {{host}}/two\n\n### Three\nPOST {{host}}/three\n";

#[tokio::test]
async fn only_the_named_requests_run_in_plan_order() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = write(temp.path(), "a.http", THREE);
    let second = write(temp.path(), "b.http", "GET {{host}}/four\n");
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        support::options(temp.path(), &host),
    );
    let plan = runner
        .plan(&[first, second])
        .expect("plan")
        .restrict(&["b.http#1".to_owned(), "a.http#Two".to_owned()])
        .expect("known ids");
    let writing = plan.writing_methods();

    let mut planned = Vec::new();
    let summary = runner
        .execute_with(plan, &mut |event| {
            if let RunEvent::RunStarted { requests } = event {
                planned = requests.into_iter().map(|r| r.id).collect();
            }
        })
        .await;

    let ran: Vec<_> = summary.results.iter().map(|r| r.id.clone()).collect();
    let order = ["a.http#Two".to_owned(), "b.http#1".to_owned()];
    assert_eq!(
        (ran, planned, recorded(&host).await, writing),
        (order.to_vec(), order.to_vec(), 2, Vec::<String>::new())
    );
}

#[tokio::test]
async fn an_id_that_is_not_planned_is_a_usage_error() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "a.http", THREE);
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        support::options(temp.path(), &host),
    );

    let Err(error) = runner
        .plan(&[file])
        .expect("plan")
        .restrict(&["a.http#One".to_owned(), "a.http#Four".to_owned()])
    else {
        panic!("unknown id accepted");
    };

    assert_eq!(error.kind(), "usage.unknown_request");
    assert!(error.to_string().contains("a.http#Four"), "{error}");
    assert!(!error.to_string().contains("a.http#One"), "{error}");
}
