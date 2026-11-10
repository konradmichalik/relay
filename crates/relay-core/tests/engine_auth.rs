mod engine_support;

use engine_support::{echo_base, engine, json, read_until_blank_line, request};
use relay_core::engine::Engine;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const CHALLENGE: &str = "HTTP/1.1 401 Unauthorized\r\n\
    WWW-Authenticate: Digest realm=\"relay@test\", qop=\"auth\", algorithm=SHA-256, \
    nonce=\"n0nce\", opaque=\"0paque\"\r\n\
    Content-Length: 0\r\nConnection: close\r\n\r\n";
const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";

/// Answers one connection per entry of `answers`, in order, and hands back the request heads.
async fn scripted_server(answers: Vec<&'static str>) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        let mut heads = Vec::new();
        for answer in answers {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let head = read_until_blank_line(&mut stream).await;
            heads.push(String::from_utf8(head).expect("utf-8"));
            stream.write_all(answer.as_bytes()).await.expect("write");
        }
        heads
    });
    (format!("http://{addr}"), handle)
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

fn param<'a>(value: &'a str, name: &str) -> &'a str {
    value
        .split(", ")
        .find_map(|pair| {
            pair.trim_start_matches("Digest ")
                .strip_prefix(&format!("{name}="))
        })
        .map_or_else(|| panic!("no {name} in {value}"), |v| v.trim_matches('"'))
}

fn sha256(input: &str) -> String {
    use std::fmt::Write as _;
    Sha256::digest(input.as_bytes())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

#[tokio::test]
async fn basic_shorthand_is_encoded() {
    let base = echo_base().await;
    let mut req = request("GET", &format!("{base}/basic"));
    req.headers = vec![("Authorization".into(), "Basic user password".into())];

    let echo = json(&engine().send(&req).await.expect("response"));

    assert_eq!(
        echo["headers"]["authorization"][0],
        "Basic dXNlcjpwYXNzd29yZA=="
    );
}

#[tokio::test]
async fn digest_answers_the_challenge_once_without_sending_the_password() {
    let (base, heads) = scripted_server(vec![CHALLENGE, OK]).await;
    let mut req = request("GET", &format!("{base}/dir/index.html?x=1"));
    req.headers = vec![("Authorization".into(), "Digest Mufasa s3cret".into())];

    let response = engine().send(&req).await.expect("response");
    let heads = heads.await.expect("server");

    assert_eq!(response.status, 200);
    assert_eq!(header(&heads[0], "authorization"), None, "{}", heads[0]);
    let answer = header(&heads[1], "authorization").expect("authorization");
    assert!(!answer.contains("s3cret"), "{answer}");
    assert_eq!(param(answer, "username"), "Mufasa");
    assert_eq!(param(answer, "uri"), "/dir/index.html?x=1");
    assert_eq!(param(answer, "algorithm"), "SHA-256");
    assert_eq!(param(answer, "opaque"), "0paque");
    assert_eq!(param(answer, "qop"), "auth");
    assert_eq!(param(answer, "nc"), "00000001");
    let cnonce = param(answer, "cnonce");
    let ha1 = sha256("Mufasa:relay@test:s3cret");
    let ha2 = sha256("GET:/dir/index.html?x=1");
    let expected = sha256(&format!("{ha1}:n0nce:00000001:{cnonce}:auth:{ha2}"));
    assert_eq!(param(answer, "response"), expected);
}

#[tokio::test]
async fn a_second_challenge_is_returned_instead_of_retried() {
    let (base, heads) = scripted_server(vec![CHALLENGE, CHALLENGE]).await;
    let mut req = request("GET", &format!("{base}/x"));
    req.headers = vec![("Authorization".into(), "Digest Mufasa wrong".into())];

    let response = engine().send(&req).await.expect("response");

    assert_eq!(response.status, 401);
    assert_eq!(heads.await.expect("server").len(), 2);
}

#[tokio::test]
async fn a_401_without_digest_challenge_is_returned() {
    let (base, heads) = scripted_server(vec![
        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\n\r\n",
    ])
    .await;
    let mut req = request("GET", &format!("{base}/x"));
    req.headers = vec![("Authorization".into(), "Digest Mufasa s3cret".into())];

    let response = engine().send(&req).await.expect("response");

    assert_eq!(response.status, 401);
    assert_eq!(heads.await.expect("server").len(), 1);
}
