//! The runner reports each step as an event, in order, through the same path as a plain run.

#[path = "runner_support/mod.rs"]
mod support;

use std::path::PathBuf;

use relay_core::engine::HttpEngine;
use relay_core::report::CheckStatus;
use relay_core::runner::{RunEvent, RunOptions, Runner, Selector};
use serde_json::Value;
use support::{recorded, start_echo, write};

const PASSING: &str = "### One\nGET {{host}}/one\n\n> {%\nclient.test(\"ok\", () => client.assert(response.status === 200));\nclient.global.set(\"seen\", \"1\");\n%}\n\n### Two\nGET {{host}}/two\n";

async fn events(options: RunOptions, files: &[PathBuf]) -> Vec<RunEvent> {
    let runner = Runner::new(HttpEngine::new().expect("engine"), options);
    let plan = runner.plan(files).expect("plan");
    let mut seen = Vec::new();
    runner
        .execute_with(plan, &mut |event| keep_steps(&mut seen, event))
        .await;
    seen
}

/// Leaves out `requestPhase`; phases have their own tests in `runner_states.rs`.
fn keep_steps(seen: &mut Vec<RunEvent>, event: RunEvent) {
    if !matches!(event, RunEvent::RequestPhase { .. }) {
        seen.push(event);
    }
}

fn types(events: &[RunEvent]) -> Vec<String> {
    events
        .iter()
        .map(|event| {
            let json = serde_json::to_value(event).expect("serialize");
            json["type"].as_str().expect("type tag").to_owned()
        })
        .collect()
}

fn json(event: &RunEvent) -> Value {
    serde_json::to_value(event).expect("serialize")
}

#[tokio::test]
async fn a_passing_run_reports_every_step_in_order() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", PASSING);

    let events = events(support::options(temp.path(), &host), &[file]).await;

    assert_eq!(
        types(&events),
        [
            "runStarted",
            "requestStarted",
            "responseReceived",
            "checkResult",
            "globalSet",
            "requestFinished",
            "requestStarted",
            "responseReceived",
            "requestFinished",
            "runFinished",
        ]
    );
    let started = json(&events[0]);
    assert_eq!(started["requests"][0]["id"], "api.http#One");
    assert_eq!(started["requests"][1]["id"], "api.http#Two");
    assert_eq!(started["requests"][1]["line"], 10);
    assert_eq!(started["requests"][1]["method"], "GET");
    let response = json(&events[2]);
    assert_eq!(response["id"], "api.http#One");
    assert_eq!(response["response"]["status"], 200);
    assert!(response["response"]["timings"]["totalMs"].is_u64());
    assert!(response["response"].get("body").is_none());
    assert_eq!(json(&events[3])["check"]["status"], "passed");
    assert_eq!(json(&events[4])["name"], "seen");
    assert_eq!(json(&events[5])["result"]["id"], "api.http#One");
    assert_eq!(json(&events[9])["summary"]["run"]["status"], "passed");
}

#[tokio::test]
async fn a_failing_check_is_reported_before_the_result() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "api.http",
        "GET {{host}}/x\n\n> {%\nclient.test(\"created\", () => client.assert(response.status === 201, \"not created\"));\n%}\n",
    );

    let events = events(support::options(temp.path(), &host), &[file]).await;

    let RunEvent::CheckResult { check, .. } = &events[3] else {
        panic!("expected a check result, got {:?}", types(&events));
    };
    assert_eq!(check.status, CheckStatus::Failed);
    assert_eq!(json(&events[4])["result"]["checks"][0]["status"], "failed");
    assert_eq!(json(&events[5])["summary"]["run"]["exitCode"], 1);
}

#[tokio::test]
async fn the_finished_result_carries_the_handler_logs() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "api.http",
        "< {% client.log(\"before\"); %}\nGET {{host}}/x\n\n> {% console.log(\"after\", response.status); %}\n",
    );

    let events = events(support::options(temp.path(), &host), &[file]).await;

    let finished = events
        .iter()
        .map(json)
        .find(|event| event["type"] == "requestFinished")
        .expect("requestFinished");
    assert_eq!(
        finished["result"]["logs"],
        serde_json::json!([
            { "handler": "preRequest", "message": "before" },
            { "handler": "response", "message": "after 200" },
        ])
    );
}

#[tokio::test]
async fn a_transport_error_finishes_the_request_without_a_response() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", "GET {{host}}/x\n");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let closed = format!("http://{}", listener.local_addr().expect("addr"));
    drop(listener);

    let events = events(support::options(temp.path(), &closed), &[file]).await;

    assert_eq!(
        types(&events),
        [
            "runStarted",
            "requestStarted",
            "requestFinished",
            "runFinished"
        ]
    );
    let finished = json(&events[2]);
    assert!(
        finished["result"]["error"]["kind"]
            .as_str()
            .is_some_and(|kind| kind.starts_with("transport.")),
        "{finished}"
    );
}

#[tokio::test]
async fn a_cancelled_run_lists_the_plan_and_finishes_without_requests() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", PASSING);
    let options = support::options(temp.path(), &host);
    options.cancel.cancel();

    let events = events(options, &[file]).await;

    assert_eq!(types(&events), ["runStarted", "runFinished"]);
    assert_eq!(
        json(&events[0])["requests"].as_array().map(Vec::len),
        Some(2)
    );
    let RunEvent::RunFinished { summary } = &events[1] else {
        panic!("expected run finished");
    };
    assert!(summary.cancelled);
    assert_eq!(summary.not_run, 2);
}

#[tokio::test]
async fn parse_errors_outside_requests_get_start_and_finish_events() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", "###\nnot a request line here\n");

    let events = events(support::options(temp.path(), "http://h"), &[file]).await;

    let kinds = types(&events);
    assert_eq!(kinds.first().map(String::as_str), Some("runStarted"));
    assert_eq!(kinds.last().map(String::as_str), Some("runFinished"));
    let started: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RunEvent::RequestStarted { request } => Some(request.id.clone()),
            _ => None,
        })
        .collect();
    let finished: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RunEvent::RequestFinished { result } => Some(result.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(started, finished);
}

#[tokio::test]
async fn private_values_are_masked_in_the_received_response() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "api.http",
        "GET {{host}}/a?t={{token}}&__header=X-Echo:{{token}}\n",
    );
    let mut options = support::options(temp.path(), &host);
    options
        .cli_private_variables
        .insert("token".to_owned(), "SUPERSECRET".to_owned());

    let events = events(options, &[file]).await;

    let RunEvent::ResponseReceived { response, .. } = &events[2] else {
        panic!("expected a response, got {:?}", types(&events));
    };
    let body = String::from_utf8(response.body.clone()).expect("utf-8 body");
    assert!(body.contains("t=***"), "{body}");
    assert!(!body.contains("SUPERSECRET"), "{body}");
    assert!(
        response
            .headers
            .iter()
            .any(|(name, value)| name == "x-echo" && value == "***"),
        "{:?}",
        response.headers
    );
    assert!(response.size_bytes > body.len());
}

#[tokio::test]
async fn a_single_request_runs_with_its_handlers_and_nothing_else() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", PASSING);
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        support::options(temp.path(), &host),
    );

    let plan = runner
        .plan_request(&file, &Selector::Key("1".to_owned()))
        .expect("plan");
    let mut seen = Vec::new();
    let summary = runner
        .execute_with(plan, &mut |event| keep_steps(&mut seen, event))
        .await;

    assert_eq!(
        types(&seen),
        [
            "runStarted",
            "requestStarted",
            "responseReceived",
            "checkResult",
            "globalSet",
            "requestFinished",
            "runFinished",
        ]
    );
    assert_eq!(summary.results.len(), 1);
    assert_eq!(summary.results[0].id, "api.http#One");
    assert_eq!(summary.results[0].globals_set, ["seen"]);
    assert_eq!(recorded(&host).await, 1);
}

#[tokio::test]
async fn a_single_request_selector_that_names_nothing_is_a_usage_error() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", PASSING);
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        support::options(temp.path(), "http://h"),
    );

    let Err(error) = runner.plan_request(&file, &Selector::Key("Three".to_owned())) else {
        panic!("expected a selection error");
    };

    assert_eq!(error.kind(), "usage.unknown_request");
    assert!(error.to_string().contains("no request `Three`"), "{error}");
}

#[test]
fn the_run_future_can_move_between_threads() {
    fn assert_send<T: Send>(_: &T) {}
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        RunOptions::new(PathBuf::from(".")),
    );
    let plan = runner.plan(&[]).expect("plan");
    let mut sink = |_| {};
    let future = runner.execute_with(plan, &mut sink);
    assert_send(&future);
}
