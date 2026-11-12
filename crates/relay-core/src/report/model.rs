use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::engine::Phase;
use crate::span::Span;
use crate::spec::SchemaCheck;

/// Outcome of one run, the input for every report format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSummary {
    pub tool_version: String,
    pub started_at: SystemTime,
    pub duration: Duration,
    pub environment: Option<String>,
    pub workspace: PathBuf,
    pub results: Vec<RequestResult>,
    /// The run was stopped (Ctrl+C) before every request was sent.
    pub cancelled: bool,
    /// Requests not started because the run was cancelled.
    pub not_run: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestResult {
    /// `file#key` as used on the command line, e.g. `api/books.http#login`.
    pub id: String,
    /// Path relative to the workspace.
    pub file: PathBuf,
    pub line: usize,
    pub name: Option<String>,
    pub request: Option<RequestInfo>,
    pub response: Option<ResponseInfo>,
    pub checks: Vec<Check>,
    pub globals_set: Vec<String>,
    /// Problems that did not stop the request, e.g. an undefined variable that became empty.
    pub warnings: Vec<ResultWarning>,
    pub error: Option<ResultError>,
    /// Headers and bodies as sent and received, when the run captures them (`-L`).
    pub exchange: Option<Exchange>,
    /// The response compared with the spec; `None` when the run has no spec or no response arrived.
    pub schema: Option<SchemaCheck>,
    /// `client.log` and `console.log` lines of the pre-request and response handlers, in call
    /// order, masked like the rest of the result. Also kept when a handler failed.
    pub logs: Vec<ScriptLog>,
}

/// One `client.log` or `console.log` call; arguments joined with spaces, objects as JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLog {
    pub handler: ScriptPhase,
    pub message: String,
}

/// Which handler of a request wrote a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptPhase {
    PreRequest,
    Response,
}

impl ScriptPhase {
    /// The name in the JSON report and the run events.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::PreRequest => "preRequest",
            Self::Response => "response",
        }
    }
}

/// What went over the wire, masked like the rest of the result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exchange {
    pub request_headers: Vec<(String, String)>,
    /// `None` when bodies are not captured or the request has none.
    pub request_body: Option<LoggedBody>,
    /// Lowercased names, in received order; empty when no response arrived.
    pub response_headers: Vec<(String, String)>,
    pub response_body: Option<LoggedBody>,
}

/// A body for the log, cut at [`crate::runner::LOG_BODY_LIMIT`] bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedBody {
    /// `None` for bodies that are not UTF-8.
    pub text: Option<String>,
    /// Size of the whole body.
    pub size_bytes: usize,
    /// `text` stops at the limit.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestInfo {
    pub method: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseInfo {
    pub status: u16,
    pub duration: Duration,
    pub size_bytes: usize,
}

/// Serialized in the shape of the JSON report; the history store keeps checks this way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
    pub message: Option<String>,
    /// Line in the `.http` file, when the check can be located.
    pub line: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Passed,
    Failed,
}

/// A request that could not run to the end; `kind` is a stable code such as `transport.refused`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultError {
    pub kind: String,
    pub message: String,
    /// Source location in the `.http` file, for parse and resolve errors.
    pub location: Option<Span>,
    /// `transport.*` errors: the phase the request was in, e.g. what hung on a timeout.
    pub phase: Option<Phase>,
    /// `script.*` errors of a handler file (`> handler.js`): that file and the line in it.
    /// Boxed, because results pass this error around by value.
    pub script_location: Option<Box<ScriptLocation>>,
}

impl ResultError {
    /// An error without location or phase.
    #[must_use]
    pub fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            location: None,
            phase: None,
            script_location: None,
        }
    }
}

/// Where in a handler file a script error happened. Serialized in the shape of the JSON report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptLocation {
    /// Relative to the workspace, `/`-separated.
    pub file: String,
    /// 1-based line in `file`, when the runtime reports one.
    pub line: Option<usize>,
}

/// A non-fatal diagnostic; it never changes the outcome or the exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultWarning {
    /// Stable code such as `resolve.missing_variable`.
    pub kind: String,
    pub message: String,
    /// Line in the `.http` file.
    pub line: usize,
}

/// How a single request ended, ordered by severity for the exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Passed,
    Failed,
    TransportError,
    ParseError,
}

impl RequestResult {
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        match self.error.as_ref().map(|error| error.kind.as_str()) {
            Some(kind) if kind.starts_with("parse.") || kind.starts_with("resolve.") => {
                Outcome::ParseError
            }
            Some(kind) if kind.starts_with("transport.") => Outcome::TransportError,
            Some(_) => Outcome::Failed,
            None if self.checks.iter().any(|c| c.status == CheckStatus::Failed) => Outcome::Failed,
            None => Outcome::Passed,
        }
    }
}

/// Exit code of a cancelled run (`docs/implementation.md` §9).
const EXIT_INTERRUPTED: u8 = 130;

/// Exit code per `docs/implementation.md` §9: `130` for a cancelled run, otherwise the most
/// severe outcome wins.
#[must_use]
pub fn exit_code(summary: &RunSummary) -> u8 {
    if summary.cancelled {
        return EXIT_INTERRUPTED;
    }
    let worst = summary
        .results
        .iter()
        .map(RequestResult::outcome)
        .max()
        .unwrap_or(Outcome::Passed);
    match worst {
        Outcome::Passed => 0,
        Outcome::Failed => 1,
        Outcome::TransportError => 2,
        Outcome::ParseError => 3,
    }
}
