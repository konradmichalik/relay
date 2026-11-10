mod engine_support;

use engine_support::{echo_base, json, raw_server, request, send};

#[tokio::test]
async fn sends_method_and_raw_target_unchanged() {
    let base = echo_base().await;
    let target = "/a%20b/%7Bx%7D?q=a%2Fb&raw=|{}&plus=a+b";
    let response = send(&request("DELETE", &format!("{base}{target}")))
        .await
        .expect("response");
    let echo = json(&response);
    assert_eq!(response.status, 200);
    assert_eq!(echo["method"], "DELETE");
    assert_eq!(echo["target"], target);
}

#[tokio::test]
async fn empty_path_becomes_slash_and_fragment_is_not_sent() {
    let base = echo_base().await;
    let echo = json(
        &send(&request("GET", &format!("{base}?x=1#frag")))
            .await
            .expect("response"),
    );
    assert_eq!(echo["target"], "/?x=1");
}

#[tokio::test]
async fn sends_accept_any_by_default_like_ijhttp() {
    let base = echo_base().await;
    let echo = json(
        &send(&request("GET", &format!("{base}/default")))
            .await
            .expect("response"),
    );
    assert_eq!(echo["headers"]["accept"], serde_json::json!(["*/*"]));
}

#[tokio::test]
async fn sends_headers_with_values_and_repeats_in_order() {
    let base = echo_base().await;
    let mut req = request("GET", &format!("{base}/headers"));
    req.headers = vec![
        ("X-Custom".into(), "a".into()),
        ("Accept".into(), "application/json".into()),
        ("x-custom".into(), "b".into()),
    ];
    let echo = json(&send(&req).await.expect("response"));
    assert_eq!(echo["headers"]["x-custom"], serde_json::json!(["a", "b"]));
    assert_eq!(
        echo["headers"]["accept"],
        serde_json::json!(["application/json"])
    );
    assert_eq!(
        echo["headers"]["host"],
        serde_json::json!([base.trim_start_matches("http://")])
    );
}

#[tokio::test]
async fn sends_body_with_content_length() {
    let base = echo_base().await;
    let mut req = request("POST", &format!("{base}/body"));
    req.headers = vec![("Content-Type".into(), "text/plain".into())];
    req.body = Some(b"hello relay".to_vec());
    let echo = json(&send(&req).await.expect("response"));
    assert_eq!(echo["bodyText"], "hello relay");
    assert_eq!(
        echo["bodySha256"],
        "d6d73b3e899f235e4c4540a978ac34c5bcd2dea1437991da046282f41844692b"
    );
    assert_eq!(echo["headers"]["content-length"], serde_json::json!(["11"]));
}

#[tokio::test]
async fn returns_status_and_response_headers() {
    let base = echo_base().await;
    let url = format!("{base}/x?__status=418&__header=X-Reply:one&__header=X-Reply:two");
    let response = send(&request("GET", &url)).await.expect("response");
    assert_eq!(response.status, 418);
    let replies: Vec<&str> = response
        .headers
        .iter()
        .filter(|(name, _)| name == "x-reply")
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(replies, ["one", "two"]);
    assert_eq!(response.header("Content-Type"), Some("application/json"));
}

#[tokio::test]
async fn fills_timings_for_plain_http() {
    let base = echo_base().await;
    let response = send(&request("GET", &format!("{base}/t")))
        .await
        .expect("response");
    let timings = &response.timings;
    assert!(timings.dns.is_some());
    assert!(timings.connect.is_some());
    assert!(timings.tls.is_none());
    assert!(timings.first_byte.is_some());
    assert!(timings.download.is_some());
    assert!(timings.total >= timings.first_byte.unwrap_or_default());
}

#[tokio::test]
async fn writes_headers_in_given_order_after_host() {
    let (base, received) = raw_server("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await;
    let mut req = request("GET", &format!("{base}/order"));
    req.headers = vec![
        ("Zeta".into(), "1".into()),
        ("Alpha".into(), "2".into()),
        ("X-API-Key".into(), "3".into()),
    ];
    let response = send(&req).await.expect("response");
    assert_eq!(response.status, 204);
    let head = String::from_utf8(received.await.expect("server")).expect("utf-8");
    let lines: Vec<&str> = head.split("\r\n").collect();
    assert_eq!(lines[0], "GET /order HTTP/1.1");
    let names: Vec<&str> = lines[1..]
        .iter()
        .filter_map(|line| line.split_once(':').map(|(name, _)| name))
        .collect();
    assert_eq!(names, ["Host", "Zeta", "Alpha", "X-Api-Key", "Accept"]);
}

#[tokio::test]
async fn given_host_header_replaces_the_derived_one() {
    let (base, received) = raw_server("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await;
    let mut req = request("GET", &format!("{base}/"));
    req.headers = vec![("host".into(), "example.test".into())];
    send(&req).await.expect("response");
    let head = String::from_utf8(received.await.expect("server")).expect("utf-8");
    assert_eq!(head.matches("Host:").count(), 1);
    assert!(head.contains("Host: example.test\r\n"));
}
