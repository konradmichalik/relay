mod common;

use common::{get, send, start, start_with};
use relay_echo_server::State;
use serde_json::json;

const RUN: (&str, &str) = ("X-Conformance-Run", "run-1");

#[tokio::test]
async fn health_answers_ok() {
    let addr = start().await;
    let res = get(addr, "/__health").await;

    assert_eq!(res.status, 200);
    assert_eq!(res.text(), "ok");
}

#[tokio::test]
async fn unknown_run_is_empty_array() {
    let addr = start().await;
    let res = get(addr, "/__runs/nothing").await;

    assert_eq!(res.status, 200);
    assert_eq!(res.header("content-type"), Some("application/json"));
    assert_eq!(res.json(), json!([]));
}

#[tokio::test]
async fn records_requests_per_run_in_arrival_order() {
    let addr = start().await;
    send(addr, "GET", "/first?a=1", &[RUN], b"").await;
    send(
        addr,
        "POST",
        "/second",
        &[("X-Conformance-Run", "other")],
        b"x",
    )
    .await;
    send(addr, "PUT", "/third?__status=204", &[RUN], b"body").await;
    get(addr, "/unrecorded").await;

    let runs = get(addr, "/__runs/run-1").await.json();
    let runs = runs.as_array().expect("array");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["method"], "GET");
    assert_eq!(runs[0]["target"], "/first?a=1");
    assert_eq!(runs[0]["headers"]["x-conformance-run"], json!(["run-1"]));
    assert_eq!(runs[1]["method"], "PUT");
    assert_eq!(runs[1]["bodyText"], "body");

    let other = get(addr, "/__runs/other").await.json();
    assert_eq!(other.as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn recorded_object_equals_echo_response() {
    let addr = start().await;
    let echo = send(addr, "POST", "/same", &[RUN], b"{}").await.json();
    let runs = get(addr, "/__runs/run-1").await.json();

    assert_eq!(runs, json!([echo]));
}

#[tokio::test]
async fn double_underscore_endpoints_are_never_recorded() {
    let addr = start().await;
    send(addr, "GET", "/__health", &[RUN], b"").await;
    send(addr, "GET", "/__runs/run-1", &[RUN], b"").await;
    send(addr, "POST", "/__globals/run-1", &[RUN], b"{}").await;

    assert_eq!(get(addr, "/__runs/run-1").await.json(), json!([]));
}

#[tokio::test]
async fn delete_forgets_the_run() {
    let addr = start().await;
    send(addr, "GET", "/x", &[RUN], b"").await;
    let res = send(addr, "DELETE", "/__runs/run-1", &[], b"").await;

    assert_eq!(res.status, 204);
    assert_eq!(get(addr, "/__runs/run-1").await.json(), json!([]));
}

#[tokio::test]
async fn globals_default_to_empty_object() {
    let addr = start().await;
    let res = get(addr, "/__globals/run-1").await;

    assert_eq!(res.status, 200);
    assert_eq!(res.json(), json!({}));
}

#[tokio::test]
async fn globals_are_stored_and_replaced() {
    let addr = start().await;
    let json_type = ("Content-Type", "application/json");
    let first = send(
        addr,
        "POST",
        "/__globals/run-1",
        &[json_type],
        br#"{"a": 1}"#,
    )
    .await;
    assert_eq!(first.status, 204);
    send(
        addr,
        "POST",
        "/__globals/run-1",
        &[json_type],
        br#"{"b": "x"}"#,
    )
    .await;

    assert_eq!(
        get(addr, "/__globals/run-1").await.json(),
        json!({ "b": "x" })
    );
    assert_eq!(get(addr, "/__globals/run-2").await.json(), json!({}));
}

#[tokio::test]
async fn globals_reject_invalid_json() {
    let addr = start().await;
    let res = send(addr, "POST", "/__globals/run-1", &[], b"{nope").await;

    assert_eq!(res.status, 400);
    assert_eq!(get(addr, "/__globals/run-1").await.json(), json!({}));
}

#[tokio::test]
async fn unknown_control_endpoints_and_methods() {
    let addr = start().await;
    assert_eq!(get(addr, "/__nope").await.status, 404);
    assert_eq!(get(addr, "/__runs/").await.status, 404);
    assert_eq!(send(addr, "PUT", "/__runs/r", &[], b"").await.status, 405);
    assert_eq!(
        send(addr, "DELETE", "/__globals/r", &[], b"").await.status,
        405
    );
}

#[tokio::test]
async fn run_id_in_path_is_percent_decoded() {
    let addr = start().await;
    send(addr, "GET", "/x", &[("X-Conformance-Run", "case a/1")], b"").await;
    let runs = get(addr, "/__runs/case%20a%2F1").await.json();

    assert_eq!(runs.as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn record_all_records_requests_without_run_header() {
    let addr = start_with(State::recording_all("all")).await;
    send(addr, "GET", "/first", &[], b"").await;
    send(addr, "POST", "/second", &[], b"x").await;
    get(addr, "/__health").await;

    let runs = get(addr, "/__runs/all").await.json();
    let runs = runs.as_array().expect("array");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["target"], "/first");
    assert_eq!(runs[1]["method"], "POST");
}

#[tokio::test]
async fn record_all_yields_to_the_run_header() {
    let addr = start_with(State::recording_all("all")).await;
    send(addr, "GET", "/tagged", &[RUN], b"").await;
    send(addr, "GET", "/untagged", &[], b"").await;

    let tagged = get(addr, "/__runs/run-1").await.json();
    assert_eq!(tagged.as_array().map(Vec::len), Some(1));
    assert_eq!(tagged[0]["target"], "/tagged");
    let all = get(addr, "/__runs/all").await.json();
    assert_eq!(all.as_array().map(Vec::len), Some(1));
    assert_eq!(all[0]["target"], "/untagged");
}
