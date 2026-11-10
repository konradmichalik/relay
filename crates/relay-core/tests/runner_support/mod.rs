//! Helpers shared by the `runner_*` tests, included with `#[path]`.
#![allow(dead_code, clippy::missing_panics_doc)]

use std::path::{Path, PathBuf};

use relay_core::engine::HttpEngine;
use relay_core::report::RunSummary;
use relay_core::runner::{RunError, RunOptions, Runner};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const RUN: &str = "runner-test";

/// Echo server that records every request; returns its base URL.
pub async fn start_echo() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(relay_echo_server::serve(
        listener,
        relay_echo_server::State::recording_all(RUN),
    ));
    format!("http://{addr}")
}

/// Number of requests the echo server at `host` has seen.
pub async fn recorded(host: &str) -> usize {
    let addr = host.trim_start_matches("http://");
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
    let request =
        format!("GET /__runs/{RUN} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).await.expect("read");
    let (_, body) = raw.split_once("\r\n\r\n").expect("http response");
    let runs: Value = serde_json::from_str(body).expect("json body");
    runs.as_array().map_or(0, Vec::len)
}

pub fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create dir");
    }
    std::fs::write(&path, text).expect("write file");
    path
}

/// Options for a workspace at `dir` with a `local` environment pointing at `host`.
pub fn options(dir: &Path, host: &str) -> RunOptions {
    let env = write(
        dir,
        "http-client.env.json",
        &format!(r#"{{"local": {{"host": "{host}"}}}}"#),
    );
    RunOptions {
        environment: Some("local".to_owned()),
        public_env_file: Some(env),
        ..RunOptions::new(dir.canonicalize().expect("workspace"))
    }
}

pub async fn run(options: RunOptions, files: &[PathBuf]) -> Result<RunSummary, RunError> {
    Runner::new(HttpEngine::new().expect("engine"), options)
        .run(files)
        .await
}

pub fn error_kind(summary: &RunSummary, index: usize) -> Option<&str> {
    summary.results[index]
        .error
        .as_ref()
        .map(|e| e.kind.as_str())
}
