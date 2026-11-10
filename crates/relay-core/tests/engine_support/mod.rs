#![allow(dead_code)]

use std::time::Duration;

use relay_core::engine::{Engine, HttpEngine, ProxyConfig, TransportError};
use relay_core::{RequestOptions, ResolvedRequest, Response};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Starts the echo server on an ephemeral port and returns `http://127.0.0.1:<port>`.
pub async fn echo_base() -> String {
    let addr = relay_echo_server::spawn(relay_echo_server::State::default())
        .await
        .expect("echo server");
    format!("http://{addr}")
}

pub fn request(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.to_owned(),
        url: url.to_owned(),
        headers: Vec::new(),
        body: None,
        options: RequestOptions::default(),
    }
}

/// Proxy variables of the developer's shell must not reroute test requests.
pub fn engine() -> HttpEngine {
    HttpEngine::new()
        .expect("engine")
        .with_proxy(ProxyConfig::none())
}

/// An engine with the proxy variables in `vars` instead of the process environment.
pub fn engine_with_proxy(vars: &[(&str, &str)]) -> HttpEngine {
    let config = ProxyConfig::from_vars(|name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    })
    .expect("proxy config");
    engine().with_proxy(config)
}

pub async fn send(request: &ResolvedRequest) -> Result<Response, TransportError> {
    engine().send(request).await
}

pub fn json(response: &Response) -> Value {
    serde_json::from_slice(&response.body).expect("echo body is JSON")
}

pub fn short_timeouts(mut request: ResolvedRequest, read: Duration) -> ResolvedRequest {
    request.options.read_timeout = read;
    request
}

/// A one-shot TCP server that answers one request with `answer` and hands back the raw request
/// head it received, so tests can see bytes the echo server normalises away.
pub async fn raw_server(answer: &'static str) -> (String, JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let received = read_until_blank_line(&mut stream).await;
        stream.write_all(answer.as_bytes()).await.expect("write");
        received
    });
    (format!("http://{addr}"), handle)
}

pub async fn read_until_blank_line<S: AsyncReadExt + Unpin>(stream: &mut S) -> Vec<u8> {
    let mut received = Vec::new();
    let mut buffer = [0_u8; 4096];
    while !received.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut buffer).await.expect("read");
        if read == 0 {
            break;
        }
        received.extend_from_slice(&buffer[..read]);
    }
    received
}
