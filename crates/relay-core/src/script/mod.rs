//! Handler runtime (M0-07): runs a `> {% ... %}` or `> file.js` response
//! handler, or a `< {% ... %}` or `< file.js` pre-request handler (v0.2), in a
//! fresh `QuickJS` context and reports tests, assertions, logs, the globals it
//! leaves behind and, for pre-request handlers, its `request.variables`. The
//! pre-request API and its observed `ijhttp` semantics are documented in
//! `runner/pre_request.rs`; `crypto` digests are computed in `crypto.rs`.
//!
//! # Semantics observed in `ijhttp` 2025.2
//!
//! Probed against the echo server with the CLI's default `GraalVM` engine and
//! read from the `JUnit` report. relay follows these rules:
//!
//! - `client.assert(cond, msg)` throws an `AssertionError` (message
//!   `Assert failed` when none is given). Only falsy `cond` fails.
//! - `client.test(name, fn)` only registers the test. Tests run in
//!   registration order after the handler body has finished.
//! - A failing assert inside a test ends that test only; the remaining tests
//!   still run and the handler counts as passed.
//! - A failing assert outside a test, or any exception in the handler body,
//!   stops the handler. No registered test runs, and every
//!   `client.global.set` of that handler is discarded.
//! - `client.global.set` inside a test survives a failing assert in that
//!   test. When a test throws a non-assertion error and no later test
//!   completes, `ijhttp` drops those globals; relay keeps them (intentional
//!   difference, not worth replicating).
//! - `client.global.get` returns the stored value with its type, `undefined`
//!   for unknown names. Globals persist across files of one run.
//! - `response.body` is the parsed JSON when the `Content-Type` is JSON and
//!   the body parses, otherwise the body text (also for invalid JSON).
//!   `application/xml`, `text/xml` and `*/*+xml` bodies are a DOM `Document`
//!   with the members `ijhttp` offers (`xml.js`). `ijhttp` parses malformed
//!   XML leniently and matches `getElementsByTagName("a:x")` on nothing;
//!   relay keeps malformed XML as text and matches the qualified name.
//! - `response.contentType.charset` is `""` when the header has none;
//!   `response.headers.valueOf` returns `null`, `valuesOf` `[]` for a
//!   missing header.
//! - `jsonPath` throws `No results for path` when nothing matches.
//! - Error positions point to the `.http` line (or the line in the handler
//!   file).
//! - `client.exit()` throws `Exit from script`. Uncaught in the handler body
//!   it stops the handler without failing it, but no registered test runs and
//!   the handler's `client.global.set` calls are discarded. Inside a test it
//!   fails that test with this message; a `try`/`catch` can catch it.
//! - `client.global.headers.set(name, value)` adds a header to every later
//!   request of the run, also across files; setting a name again replaces it
//!   (last value wins). A header the request sets itself, in any case, wins
//!   over the global one. Global headers are kept when the handler fails or
//!   exits and are not touched by `client.global.clearAll()`.
//! - `request.environment.get(name)` returns the value of the selected
//!   environment (private over public), `null` for unknown names.
//! - `request.variables.get(name)` returns what the request's pre-request
//!   handlers set with `request.variables.set`, with its type (`42`, `true`,
//!   objects and arrays), and the same object on every call. A value set to
//!   `null` or `undefined` reads as the text `"null"`. Every other name is
//!   `null`: in-place, environment, `-V` and global values, dynamic variables,
//!   and names of another request. There is no `set` (calling it is a
//!   `TypeError`). Probed on 2026-11-12; `ijhttp`'s shim
//!   (`js-graalvm-response-handler.js`) reads `getSessionVariable(name)`.
//! - `client.log` and `console.log` output does not appear on `ijhttp`'s
//!   command line at any `-L` level, nor in its `JUnit` report; with the
//!   progress bar on, only fragments of multi-line JSON values flicker past.
//!   relay keeps it in [`HandlerOutcome::logs`] (the runner masks it and puts
//!   it into the result).
//! - `ijhttp` 2025.2 defines neither `sleep`, `setTimeout` nor top-level
//!   `await`, and has no `client.global.headers.clear`, `response.cookies`,
//!   `response.cookiesByName`, `client.variables` or `crypto` (all
//!   `undefined`). relay offers the timing helpers and `headers.clear(name)`
//!   as documented by `JetBrains`.
//!
//! # relay additions
//!
//! - The handler may use top-level `await`. Timers run on a small loop in
//!   [`run_response_handler`] (no async executor), so the call blocks the
//!   thread while a handler sleeps.
//! - Unimplemented `JetBrains` members (`client.variables`,
//!   `response.cookies*`, in response handlers `request.*` except `method`,
//!   `environment` and `variables`, and `crypto`, in pre-request handlers
//!   `request.iteration`, `request.templateValue` and `crypto.subtle`,
//!   `jsonPath` beyond `$.a['b'][0]`) raise `script.unsupported_api`, even
//!   when the handler catches the error.
//! - A handler fails (globals discarded) on an exception, an assert outside a
//!   test, an unsupported member, a timeout or memory exhaustion.
//!
//! # Limits
//!
//! Each handler gets its own runtime with [`Limits::default`]: 2 s wall time
//! (body, timers and tests together) and 64 MiB heap. Collecting the result
//! afterwards gets its own budget of the same length and calls no builtin the
//! handler could have replaced.

mod crypto;
mod outcome;
mod runtime;
mod scan;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use crate::exchange::Response;
use crate::resolve::RequestView;

pub use runtime::{run_pre_request_handler, run_response_handler};
pub use scan::{Assigned, assigned_names};

/// Global variables by name, as `client.global` sees them.
pub type Globals = BTreeMap<String, serde_json::Value>;

/// Everything a response handler can read.
#[derive(Debug, Clone, Copy)]
pub struct HandlerInput<'a> {
    pub response: &'a Response,
    pub method: &'a str,
    pub url: &'a str,
    pub globals: &'a Globals,
    /// Headers from `client.global.headers` so far, in the order they are added to requests.
    pub global_headers: &'a [(String, String)],
    /// Values of the selected environment for `request.environment.get`.
    pub environment: &'a Globals,
    /// What the request's pre-request handlers set with `request.variables.set`, for
    /// `request.variables.get`.
    pub variables: &'a Globals,
    pub origin: HandlerOrigin<'a>,
    pub limits: Limits,
}

/// Everything a pre-request handler can read.
#[derive(Debug, Clone, Copy)]
pub struct PreRequestInput<'a> {
    pub request: &'a RequestView,
    pub globals: &'a Globals,
    pub global_headers: &'a [(String, String)],
    /// Values of the selected environment for `request.environment.get`.
    pub environment: &'a Globals,
    /// `request.variables` set by earlier pre-request handlers of the same request.
    pub variables: &'a Globals,
    pub origin: HandlerOrigin<'a>,
    pub limits: Limits,
}

/// Where the script text comes from, so positions point into that file.
#[derive(Debug, Clone, Copy)]
pub struct HandlerOrigin<'a> {
    /// The `.http` file for inline handlers, the `.js` file otherwise.
    pub path: &'a Path,
    /// 1-based line of the script's first character in `path`.
    pub first_line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub time: Duration,
    pub memory_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(2),
            memory_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Result of one handler run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HandlerOutcome {
    pub tests: Vec<TestResult>,
    /// Failed `client.assert` calls outside `client.test`; the first one stops the handler.
    pub assertion_failures: Vec<CheckFailure>,
    /// Lines from `client.log` and `console.log`, in call order.
    pub logs: Vec<String>,
    /// Globals after the handler; equal to the input when the handler failed or exited.
    pub globals: Globals,
    /// Global headers after the handler; kept even when the handler failed.
    pub global_headers: Vec<(String, String)>,
    /// `request.variables` after a pre-request handler, equal to the input when it failed;
    /// always empty for response handlers, which can only read them.
    pub variables: Globals,
    pub error: Option<ScriptError>,
}

impl HandlerOutcome {
    /// True when every test passed, no assertion failed and no error occurred.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.error.is_none()
            && self.assertion_failures.is_empty()
            && self.tests.iter().all(TestResult::passed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    pub name: String,
    pub failure: Option<CheckFailure>,
}

impl TestResult {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.failure.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckFailure {
    pub message: String,
    /// Line in [`HandlerOrigin::path`].
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub kind: ScriptErrorKind,
    pub message: String,
    /// Line in [`HandlerOrigin::path`].
    pub line: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScriptErrorKind {
    Exception,
    Timeout,
    UnsupportedApi,
}

impl ScriptErrorKind {
    /// Stable identifier (`docs/implementation.md` §9); counts as a failed check.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Exception => "script.exception",
            Self::Timeout => "script.timeout",
            Self::UnsupportedApi => "script.unsupported_api",
        }
    }
}
