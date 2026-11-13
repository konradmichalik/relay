mod engine_support;

use std::time::Duration;

use engine_support::{echo_base, raw_server, request, send, short_timeouts};
use relay_core::engine::{Phase, TransportErrorKind};
use tokio::net::TcpListener;

#[tokio::test]
async fn slow_response_hits_read_timeout_in_first_byte_phase() {
    let base = echo_base().await;
    let req = short_timeouts(
        request("GET", &format!("{base}/slow?__delay=2000")),
        Duration::from_millis(100),
    );
    let error = send(&req).await.expect_err("timeout");
    assert_eq!(error.kind, TransportErrorKind::Timeout);
    assert_eq!(error.kind.code(), "transport.timeout");
    assert_eq!(error.phase, Some(Phase::FirstByte));
}

#[tokio::test]
async fn closed_port_is_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    let error = send(&request("GET", &format!("http://{addr}/")))
        .await
        .expect_err("refused");
    assert_eq!(error.kind.code(), "transport.refused");
    assert_eq!(error.phase, Some(Phase::Connect));
}

#[tokio::test]
async fn unknown_host_is_a_dns_error() {
    let error = send(&request("GET", "http://relay-test.invalid/"))
        .await
        .expect_err("dns");
    assert_eq!(error.kind.code(), "transport.dns");
}

#[tokio::test]
async fn unsupported_scheme_is_invalid_url() {
    let error = send(&request("GET", "ftp://127.0.0.1/file"))
        .await
        .expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_url");
}

#[tokio::test]
async fn target_hyper_cannot_represent_is_invalid_url_not_reencoded() {
    let error = send(&request("GET", "http://127.0.0.1:1/a b"))
        .await
        .expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_url");
}

#[tokio::test]
async fn missing_host_is_invalid_url() {
    let error = send(&request("GET", "http:///path"))
        .await
        .expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_url");
}

#[tokio::test]
async fn invalid_header_name_is_rejected_before_sending() {
    let mut req = request("GET", "http://127.0.0.1:1/");
    req.headers = vec![("Bad Name".into(), "x".into())];
    let error = send(&req).await.expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_request");
}

#[tokio::test]
async fn out_of_range_port_is_invalid_url_not_the_default_port() {
    let error = send(&request("GET", "http://127.0.0.1:99999/"))
        .await
        .expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_url");
}

#[tokio::test]
async fn non_numeric_port_is_invalid_url() {
    let error = send(&request("GET", "http://127.0.0.1:nope/"))
        .await
        .expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_url");
}

#[tokio::test]
async fn invalid_url_message_does_not_echo_the_url() {
    let error = send(&request("GET", "http://127.0.0.1:1/a b?token=s3cret"))
        .await
        .expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_url");
    assert!(!error.message.contains("s3cret"), "{}", error.message);
}

#[tokio::test]
async fn invalid_header_value_message_names_the_header_but_not_the_value() {
    let mut req = request("GET", "http://127.0.0.1:1/");
    req.headers = vec![("Authorization".into(), "Bearer s3cret\nx".into())];
    let error = send(&req).await.expect_err("invalid");
    assert_eq!(error.kind.code(), "transport.invalid_request");
    assert!(error.message.contains("Authorization"), "{}", error.message);
    assert!(!error.message.contains("s3cret"), "{}", error.message);
}

#[tokio::test]
async fn huge_connection_timeout_means_no_deadline_instead_of_a_panic() {
    let base = echo_base().await;
    let mut req = request("GET", &format!("{base}/ping"));
    req.options.connection_timeout = Duration::from_secs(u64::MAX);
    req.options.read_timeout = Duration::from_secs(u64::MAX);
    let response = send(&req).await.expect("response");
    assert_eq!(response.status, 200);
}

#[tokio::test]
async fn announced_body_above_the_limit_is_body_too_large() {
    let (base, _received) =
        raw_server("HTTP/1.1 200 OK\r\nContent-Length: 104857601\r\n\r\npartial").await;
    let error = send(&request("GET", &format!("{base}/")))
        .await
        .expect_err("too large");
    assert_eq!(error.kind.code(), "transport.body_too_large");
    assert_eq!(error.phase, Some(Phase::Download));
}

#[tokio::test]
async fn a_request_can_lower_the_body_limit() {
    let (base, _received) =
        raw_server("HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nhello world").await;
    let mut req = request("GET", &format!("{base}/"));
    req.options.max_body_bytes = 5;
    let error = send(&req).await.expect_err("too large");
    assert_eq!(error.kind.code(), "transport.body_too_large");
}
