mod common;

use common::{get, start};
use serde_json::json;
use std::time::{Duration, Instant};

#[tokio::test]
async fn status_parameter_sets_status_and_is_hidden_from_query() {
    let addr = start().await;
    let res = get(addr, "/x?a=1&__status=201").await;

    assert_eq!(res.status, 201);
    let echo = res.json();
    assert_eq!(echo["query"], json!({ "a": ["1"] }));
    assert_eq!(echo["target"], "/x?a=1&__status=201");
}

#[tokio::test]
async fn status_parameter_supports_error_codes() {
    let addr = start().await;
    assert_eq!(get(addr, "/x?__status=503").await.status, 503);
}

#[tokio::test]
async fn delay_parameter_waits_before_responding() {
    let addr = start().await;
    let started = Instant::now();
    let res = get(addr, "/slow?__delay=250").await;

    assert!(started.elapsed() >= Duration::from_millis(250));
    assert_eq!(res.json()["query"], json!({}));
}

#[tokio::test]
async fn header_parameter_adds_response_headers() {
    let addr = start().await;
    let res = get(
        addr,
        "/h?__header=X-One:1&__header=Set-Cookie:a%3Db&__header=Set-Cookie:c=d",
    )
    .await;

    assert_eq!(res.header("x-one"), Some("1"));
    assert_eq!(res.header_values("set-cookie"), vec!["a=b", "c=d"]);
    assert_eq!(res.header("content-type"), Some("application/json"));
}

#[tokio::test]
async fn body_parameter_replaces_echo_with_json() {
    let addr = start().await;
    let res = get(addr, "/b?__body=%7B%22token%22%3A%22abc%22%7D&__status=202").await;

    assert_eq!(res.status, 202);
    assert_eq!(res.header("content-type"), Some("application/json"));
    assert_eq!(res.text(), r#"{"token":"abc"}"#);
}

#[tokio::test]
async fn body_parameter_with_plain_text() {
    let addr = start().await;
    let res = get(addr, "/b?__body=hello%20world").await;

    assert_eq!(res.header("content-type"), Some("text/plain"));
    assert_eq!(res.text(), "hello world");
}

#[tokio::test]
async fn header_parameter_can_override_content_type() {
    let addr = start().await;
    let res = get(
        addr,
        "/b?__body=%3Cx%2F%3E&__header=Content-Type:application/xml",
    )
    .await;

    assert_eq!(res.header_values("content-type"), vec!["application/xml"]);
    assert_eq!(res.text(), "<x/>");
}

#[tokio::test]
async fn invalid_control_values_are_rejected() {
    let addr = start().await;
    assert_eq!(get(addr, "/x?__status=abc").await.status, 400);
    assert_eq!(get(addr, "/x?__status=99").await.status, 400);
    assert_eq!(get(addr, "/x?__delay=-1").await.status, 400);
    assert_eq!(get(addr, "/x?__header=NoColon").await.status, 400);
}

#[tokio::test]
async fn unknown_double_underscore_parameters_are_hidden_from_query() {
    let addr = start().await;
    let echo = get(addr, "/x?__other=1&b=2").await.json();

    assert_eq!(echo["query"], json!({ "b": ["2"] }));
}
