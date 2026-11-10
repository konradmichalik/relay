//! Shared helpers for the `resolve_*` tests, included with `#[path]`.
#![allow(
    dead_code,
    clippy::must_use_candidate,
    clippy::missing_panics_doc,
    clippy::new_without_default
)]

use std::fs;
use std::path::{Path, PathBuf};

use relay_core::resolve::{ResolveContext, Resolved, resolve};
use relay_core::{ParsedFile, Severity, parse_file};
use tempfile::TempDir;

pub struct Workspace {
    pub dir: TempDir,
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("tempdir"),
        }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn write(&self, rel: &str, content: &[u8]) -> PathBuf {
        let path = self.root().join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(&path, content).expect("write");
        path
    }

    /// Writes `text` to `rel` and parses it from there.
    pub fn parse_at(&self, rel: &str, text: &str) -> ParsedFile {
        let path = self.write(rel, text.as_bytes());
        let parsed = parse_file(&path, text);
        assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
        parsed
    }

    pub fn parse(&self, text: &str) -> ParsedFile {
        self.parse_at("requests.http", text)
    }

    pub fn ctx(&self) -> ResolveContext {
        ResolveContext::new(self.root().to_path_buf())
    }
}

/// Resolves the last request of the file and expects success.
pub fn ok(parsed: &ParsedFile, ctx: &ResolveContext) -> Resolved {
    let request = parsed.requests.last().expect("a request");
    match resolve(parsed, request, ctx) {
        Ok(resolved) => resolved,
        Err(diagnostics) => panic!("expected success, got {diagnostics:#?}"),
    }
}

/// Resolves the last request of the file and returns the error codes.
pub fn error_codes(parsed: &ParsedFile, ctx: &ResolveContext) -> Vec<&'static str> {
    let request = parsed.requests.last().expect("a request");
    let diagnostics = resolve(parsed, request, ctx).expect_err("expected an error");
    assert!(diagnostics.iter().all(|d| d.severity == Severity::Error));
    diagnostics.iter().map(|d| d.kind.code()).collect()
}

pub fn url(parsed: &ParsedFile, ctx: &ResolveContext) -> String {
    ok(parsed, ctx).request.url
}

pub fn body_text(resolved: &Resolved) -> String {
    String::from_utf8(resolved.request.body.clone().expect("a body")).expect("utf-8 body")
}
