//! Helpers shared by the `auth_*` tests, included with `#[path]`.
#![allow(dead_code, clippy::missing_panics_doc)]

use std::fs;
use std::path::Path;

use relay_core::auth::TokenCache;
use relay_core::engine::HttpEngine;
use relay_core::env::{EnvFiles, load_env};
use relay_core::resolve::{ResolveContext, Resolved, resolve};
use relay_core::{Diagnostic, ParsedFile, parse_file};
use serde_json::Value;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub const RUN: &str = "auth-test";

/// Echo server that records every request; returns `127.0.0.1:<port>`.
pub async fn start_echo() -> String {
    let addr = relay_echo_server::spawn(relay_echo_server::State::recording_all(RUN))
        .await
        .expect("echo server");
    addr.to_string()
}

/// The requests the echo server at `addr` recorded, in arrival order.
pub async fn recorded(addr: &str) -> Vec<Value> {
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
    let request =
        format!("GET /__runs/{RUN} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).await.expect("read");
    let (_, body) = raw.split_once("\r\n\r\n").expect("http response");
    let runs: Value = serde_json::from_str(body).expect("json body");
    runs.as_array().cloned().unwrap_or_default()
}

/// `?__body=…` that makes the echo server answer with `json`.
pub fn answer(json: &str) -> String {
    let encoded: String = json
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("?__body={encoded}")
}

pub struct Setup {
    pub dir: TempDir,
    pub parsed: ParsedFile,
    pub ctx: ResolveContext,
}

/// A workspace with env `dev` from `public` and `private` (JSON of the `dev` object) and `http`.
pub fn setup(public: &str, private: &str, http: &str) -> Setup {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    let public_path = write(
        root,
        "http-client.env.json",
        &format!(r#"{{"dev": {public}}}"#),
    );
    let private_path = write(
        root,
        "http-client.private.env.json",
        &format!(r#"{{"dev": {private}}}"#),
    );
    let files = EnvFiles {
        public: Some(public_path),
        private: Some(private_path),
        outside_workspace: Vec::new(),
    };
    let mut ctx = ResolveContext::new(root.to_path_buf());
    ctx.env = load_env(&files, Some("dev")).expect("env loads");
    let path = write(root, "api.http", http);
    let parsed = parse_file(&path, http);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    Setup { dir, parsed, ctx }
}

fn write(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    fs::write(&path, text).expect("write");
    path
}

pub fn engine() -> HttpEngine {
    HttpEngine::new().expect("engine")
}

impl Setup {
    /// Acquires the tokens of request `index` into the context and resolves it.
    pub async fn prepare_and_resolve(
        &mut self,
        cache: &mut TokenCache,
        index: usize,
    ) -> Result<Resolved, Vec<Diagnostic>> {
        let request = &self.parsed.requests[index];
        cache
            .prepare(&engine(), &self.parsed, request, &mut self.ctx)
            .await?;
        resolve(&self.parsed, request, &self.ctx)
    }
}

pub fn header<'a>(resolved: &'a Resolved, name: &str) -> Option<&'a str> {
    resolved
        .request
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

pub fn codes(diagnostics: &[Diagnostic]) -> Vec<&'static str> {
    diagnostics.iter().map(|d| d.kind.code()).collect()
}
