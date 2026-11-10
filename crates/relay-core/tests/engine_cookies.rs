//! The engine reads and fills a [`CookieJar`] passed in by the runner.

#[path = "engine_support/mod.rs"]
mod support;

use relay_core::engine::{CookieJar, Engine};
use serde_json::Value;
use support::{echo_base, engine, json, request};

const SET_SESSION: &str = "/set?__header=Set-Cookie:sess%3Dabc%3B%20Path%3D/";

fn cookie_header(echo: &Value) -> Option<Vec<String>> {
    echo["headers"]["cookie"].as_array().map(|values| {
        values
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_owned())
            .collect()
    })
}

#[tokio::test]
async fn cookies_from_one_response_are_sent_on_the_next_request() {
    let base = echo_base().await;
    let engine = engine();
    let mut jar = CookieJar::new();

    let first = engine
        .send_with_jar(&request("GET", &format!("{base}{SET_SESSION}")), &mut jar)
        .await
        .expect("first");
    let second = engine
        .send_with_jar(&request("GET", &format!("{base}/echo")), &mut jar)
        .await
        .expect("second");

    assert_eq!(cookie_header(&json(&first)), None);
    assert_eq!(
        cookie_header(&json(&second)),
        Some(vec!["sess=abc".to_owned()])
    );
}

#[tokio::test]
async fn own_cookie_header_comes_first_and_is_merged() {
    let base = echo_base().await;
    let engine = engine();
    let mut jar = CookieJar::new();
    engine
        .send_with_jar(&request("GET", &format!("{base}{SET_SESSION}")), &mut jar)
        .await
        .expect("first");
    let mut own = request("GET", &format!("{base}/echo"));
    own.headers.push(("Cookie".to_owned(), "mine=1".to_owned()));

    let response = engine.send_with_jar(&own, &mut jar).await.expect("second");

    assert_eq!(
        cookie_header(&json(&response)),
        Some(vec!["mine=1; sess=abc".to_owned()])
    );
}

#[tokio::test]
async fn a_cookie_set_by_a_redirect_reaches_the_next_hop() {
    let base = echo_base().await;
    let url = format!(
        "{base}/r?__status=302&__header=Location:/landed&__header=Set-Cookie:redir%3D1%3B%20Path%3D/"
    );
    let mut jar = CookieJar::new();

    let response = engine()
        .send_with_jar(&request("GET", &url), &mut jar)
        .await
        .expect("redirect");

    let echo = json(&response);
    assert_eq!(echo["path"], "/landed");
    assert_eq!(cookie_header(&echo), Some(vec!["redir=1".to_owned()]));
}

#[tokio::test]
async fn without_the_jar_option_cookies_are_sent_but_not_stored() {
    let base = echo_base().await;
    let engine = engine();
    let mut jar = CookieJar::new();
    engine
        .send_with_jar(&request("GET", &format!("{base}{SET_SESSION}")), &mut jar)
        .await
        .expect("first");
    let mut no_jar = request(
        "GET",
        &format!("{base}/echo?__header=Set-Cookie:nojar%3D1%3B%20Path%3D/"),
    );
    no_jar.options.use_cookie_jar = false;

    let skipped = engine
        .send_with_jar(&no_jar, &mut jar)
        .await
        .expect("no jar");
    let after = engine
        .send_with_jar(&request("GET", &format!("{base}/echo")), &mut jar)
        .await
        .expect("after");

    assert_eq!(
        cookie_header(&json(&skipped)),
        Some(vec!["sess=abc".to_owned()])
    );
    assert_eq!(
        cookie_header(&json(&after)),
        Some(vec!["sess=abc".to_owned()])
    );
}

#[tokio::test]
async fn plain_send_keeps_no_cookies_between_requests() {
    let base = echo_base().await;
    let engine = engine();
    engine
        .send(&request("GET", &format!("{base}{SET_SESSION}")))
        .await
        .expect("first");

    let second = engine
        .send(&request("GET", &format!("{base}/echo")))
        .await
        .expect("second");

    assert_eq!(cookie_header(&json(&second)), None);
}
