mod engine_support;

use engine_support::{echo_base, json, read_until_blank_line, request, send};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

#[tokio::test]
async fn follows_302_and_switches_post_to_get_without_body() {
    let base = echo_base().await;
    let mut req = request(
        "POST",
        &format!("{base}/start?__status=302&__header=Location:/next"),
    );
    req.headers = vec![("Content-Type".into(), "text/plain".into())];
    req.body = Some(b"payload".to_vec());
    let response = send(&req).await.expect("response");
    let echo = json(&response);
    assert_eq!(response.status, 200);
    assert_eq!(echo["target"], "/next");
    assert_eq!(echo["method"], "GET");
    assert_eq!(echo["bodyText"], "");
    assert!(echo["headers"].get("content-length").is_none());
    assert!(echo["headers"].get("content-type").is_none());
}

#[tokio::test]
async fn follows_307_keeping_method_and_body() {
    let base = echo_base().await;
    let mut req = request(
        "PUT",
        &format!("{base}/start?__status=307&__header=Location:next"),
    );
    req.body = Some(b"payload".to_vec());
    let echo = json(&send(&req).await.expect("response"));
    assert_eq!(echo["target"], "/next");
    assert_eq!(echo["method"], "PUT");
    assert_eq!(echo["bodyText"], "payload");
}

#[tokio::test]
async fn follows_absolute_location() {
    let base = echo_base().await;
    let url = format!("{base}/a?__status=301&__header=Location:{base}/abs%7Cx");
    let echo = json(&send(&request("GET", &url)).await.expect("response"));
    assert_eq!(echo["target"], "/abs|x");
}

#[tokio::test]
async fn returns_redirect_when_following_is_off() {
    let base = echo_base().await;
    let mut req = request(
        "GET",
        &format!("{base}/start?__status=302&__header=Location:/next"),
    );
    req.options.follow_redirects = false;
    let response = send(&req).await.expect("response");
    assert_eq!(response.status, 302);
    assert_eq!(response.header("location"), Some("/next"));
}

#[tokio::test]
async fn stops_after_ten_redirects() {
    let base = redirect_loop_server().await;
    let error = send(&request("GET", &format!("{base}/loop")))
        .await
        .expect_err("too many");
    assert_eq!(error.kind.code(), "transport.too_many_redirects");
}

#[tokio::test]
async fn stops_at_the_redirect_limit_of_the_request() {
    let base = redirect_loop_server().await;
    let mut req = request("GET", &format!("{base}/loop"));
    req.options.max_redirects = 2;
    let error = send(&req).await.expect_err("too many");
    assert_eq!(error.kind.code(), "transport.too_many_redirects");
    assert!(
        error.message.starts_with("more than 2 redirects"),
        "{}",
        error.message
    );

    req.options.max_redirects = 0;
    let error = send(&req).await.expect_err("none allowed");
    assert!(
        error.message.starts_with("more than 0 redirects"),
        "{}",
        error.message
    );
}

async fn redirect_loop_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.expect("accept");
            read_until_blank_line(&mut stream).await;
            let answer = "HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\n\r\n";
            stream.write_all(answer.as_bytes()).await.expect("write");
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn cross_origin_redirect_drops_credentials_including_proxy_authorization() {
    let first = echo_base().await;
    let second = echo_base().await;
    let mut req = request(
        "GET",
        &format!("{first}/start?__status=302&__header=Location:{second}/next"),
    );
    req.headers = vec![
        ("Authorization".into(), "Bearer a".into()),
        ("Proxy-Authorization".into(), "Basic b".into()),
        ("X-Kept".into(), "yes".into()),
    ];
    let echo = json(&send(&req).await.expect("response"));
    assert_eq!(echo["target"], "/next");
    assert!(echo["headers"].get("authorization").is_none(), "{echo}");
    assert!(
        echo["headers"].get("proxy-authorization").is_none(),
        "{echo}"
    );
    assert!(echo["headers"].get("x-kept").is_some(), "{echo}");
}
