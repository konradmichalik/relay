mod common;

use common::{get, send, start};
use serde_json::json;

#[tokio::test]
async fn echoes_method_target_path_and_query() {
    let addr = start().await;
    let res = send(addr, "PATCH", "/api/books?limit=2&tag=a&tag=b", &[], b"").await;

    assert_eq!(res.status, 200);
    assert_eq!(res.header("content-type"), Some("application/json"));
    let echo = res.json();
    assert_eq!(echo["method"], "PATCH");
    assert_eq!(echo["target"], "/api/books?limit=2&tag=a&tag=b");
    assert_eq!(echo["path"], "/api/books");
    assert_eq!(echo["query"], json!({ "limit": ["2"], "tag": ["a", "b"] }));
}

#[tokio::test]
async fn target_keeps_percent_encoding_and_odd_characters() {
    let addr = start().await;
    let target = "/a%2Fb/%7Bx%7D?q=%20+1&e=&flag&k=%C3%A4|{x}";
    let echo = get(addr, target).await.json();

    assert_eq!(echo["target"], target);
    assert_eq!(echo["path"], "/a%2Fb/%7Bx%7D");
    assert_eq!(
        echo["query"],
        json!({ "q": ["  1"], "e": [""], "flag": [""], "k": ["ä|{x}"] })
    );
}

#[tokio::test]
async fn no_query_gives_empty_object() {
    let addr = start().await;
    let echo = get(addr, "/plain").await.json();

    assert_eq!(echo["query"], json!({}));
    assert_eq!(echo["body"], json!(null));
    assert_eq!(echo["bodyText"], "");
    assert_eq!(
        echo["bodySha256"],
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[tokio::test]
async fn headers_are_lowercased_and_repeated_values_kept_in_order() {
    let addr = start().await;
    let headers = [("X-Custom", "a"), ("x-CUSTOM", "b"), ("Accept", "*/*")];
    let echo = send(addr, "GET", "/h", &headers, b"").await.json();

    assert_eq!(echo["headers"]["x-custom"], json!(["a", "b"]));
    assert_eq!(echo["headers"]["accept"], json!(["*/*"]));
    assert_eq!(echo["headers"]["connection"], json!(["close"]));
    assert!(echo["headers"].get("X-Custom").is_none());
}

#[tokio::test]
async fn json_body_is_parsed() {
    let addr = start().await;
    let body = br#"{"title": "Dune"}"#;
    let headers = [("Content-Type", "application/json; charset=utf-8")];
    let echo = send(addr, "POST", "/api/books", &headers, body)
        .await
        .json();

    assert_eq!(echo["body"], json!({ "title": "Dune" }));
    assert_eq!(echo["bodyText"], r#"{"title": "Dune"}"#);
    assert_eq!(
        echo["bodySha256"],
        "13a79c51f450b2e04034c22eccf4857d242d4947a9ee5fdefdc9a7290d42b113"
    );
}

#[tokio::test]
async fn structured_json_suffix_is_parsed() {
    let addr = start().await;
    let headers = [("Content-Type", "application/problem+json")];
    let echo = send(addr, "POST", "/p", &headers, b"[1, 2]").await.json();

    assert_eq!(echo["body"], json!([1, 2]));
}

#[tokio::test]
async fn non_json_or_invalid_json_body_is_null() {
    let addr = start().await;
    let text = [("Content-Type", "text/plain")];
    let echo = send(addr, "POST", "/t", &text, br#"{"a": 1}"#).await.json();
    assert_eq!(echo["body"], json!(null));
    assert_eq!(echo["bodyText"], r#"{"a": 1}"#);

    let json_type = [("Content-Type", "application/json")];
    let echo = send(addr, "POST", "/t", &json_type, b"{broken")
        .await
        .json();
    assert_eq!(echo["body"], json!(null));
    assert_eq!(echo["bodyText"], "{broken");
}

#[tokio::test]
async fn binary_body_is_lossy_text_with_exact_hash() {
    let addr = start().await;
    let echo = send(addr, "PUT", "/bin", &[], &[0xff, b'a']).await.json();

    assert_eq!(echo["bodyText"], "\u{fffd}a");
    assert_eq!(
        echo["bodySha256"],
        "6446546190caef8efbaf9e738e2fe8ac30583ec4bf2c0f6468f8c4a47bda0e91"
    );
}
