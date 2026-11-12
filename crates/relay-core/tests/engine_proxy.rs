mod engine_support;

use std::sync::Arc;

use engine_support::{echo_base, engine, engine_with_proxy, json, raw_server, request};
use relay_core::engine::{Engine, ProxyConfig, TransportErrorKind};

const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";

#[tokio::test]
async fn http_targets_go_to_the_proxy_in_absolute_form_with_credentials() {
    let (proxy, received) = raw_server(OK).await;
    let proxy = proxy.replace("http://", "http://us%40er:p%3Ass@");
    let engine = engine_with_proxy(&[("HTTP_PROXY", &proxy)]);

    // `.invalid` never resolves, so the answer proves that only the proxy was contacted.
    let response = engine
        .send(&request("GET", "http://relay.invalid:8080/path?q=1"))
        .await
        .expect("response");
    let head = String::from_utf8(received.await.expect("proxy")).expect("utf-8");

    assert_eq!(response.status, 200);
    assert!(
        head.starts_with("GET http://relay.invalid:8080/path?q=1 HTTP/1.1\r\n"),
        "{head}"
    );
    assert!(head.contains("\r\nHost: relay.invalid:8080\r\n"), "{head}");
    // base64("us@er:p:ss")
    assert!(
        head.contains("\r\nProxy-Authorization: Basic dXNAZXI6cDpzcw==\r\n"),
        "{head}"
    );
}

#[tokio::test]
async fn no_proxy_hosts_are_reached_directly() {
    let base = echo_base().await;
    let engine = engine_with_proxy(&[
        ("HTTP_PROXY", "http://127.0.0.1:9"),
        ("NO_PROXY", "example.org, 127.0.0.1"),
    ]);

    let response = engine
        .send(&request("GET", &format!("{base}/direct")))
        .await
        .expect("response");

    assert_eq!(json(&response)["target"], "/direct");
}

#[tokio::test]
async fn a_refused_connect_is_a_proxy_error() {
    let (proxy, received) =
        raw_server("HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n").await;
    let engine = engine_with_proxy(&[("HTTPS_PROXY", &proxy)]);

    let error = engine
        .send(&request("GET", "https://relay.invalid/x"))
        .await
        .expect_err("refused");
    let head = String::from_utf8(received.await.expect("proxy")).expect("utf-8");

    assert_eq!(error.kind, TransportErrorKind::Proxy);
    assert!(error.message.contains("407"), "{}", error.message);
    assert_eq!(
        head,
        "CONNECT relay.invalid:443 HTTP/1.1\r\nHost: relay.invalid:443\r\n\r\n"
    );
}

#[tokio::test]
async fn a_request_proxy_replaces_the_engine_proxy() {
    let (proxy, received) = raw_server(OK).await;
    let mut req = request("GET", "http://relay.invalid/manual");
    req.options.proxy = Some(Arc::new(ProxyConfig::manual(&proxy, "").expect("manual")));

    let response = engine().send(&req).await.expect("response");
    let head = String::from_utf8(received.await.expect("proxy")).expect("utf-8");

    assert_eq!(response.status, 200);
    assert!(
        head.starts_with("GET http://relay.invalid/manual HTTP/1.1\r\n"),
        "{head}"
    );
}

#[tokio::test]
async fn a_request_without_proxy_goes_direct_despite_the_environment() {
    let base = echo_base().await;
    let engine = engine_with_proxy(&[("HTTP_PROXY", "http://127.0.0.1:9")]);
    let mut req = request("GET", &format!("{base}/direct"));
    req.options.proxy = Some(Arc::new(ProxyConfig::none()));

    let response = engine.send(&req).await.expect("response");

    assert_eq!(json(&response)["target"], "/direct");
}
