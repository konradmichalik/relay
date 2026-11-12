use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::diagnostic::DiagnosticKind;
use crate::exchange::{ResolvedRequest, Response};
use crate::paths::{PathError, trusted_path};
use crate::report::{Check, CheckStatus, ResultError, ScriptLocation};
use crate::resolve::Trust;
use crate::script::{
    HandlerInput, HandlerOrigin, HandlerOutcome, Limits, ScriptError, run_response_handler,
};
use crate::syntax::{Handler, HandlerKind, ParsedFile};

/// `ijhttp` reports a failed assertion outside `client.test` under this name.
const HANDLER_CHECK: &str = "Response Handler";

pub(super) struct HandlerRun<'a> {
    pub sent: &'a ResolvedRequest,
    pub response: &'a Response,
    pub environment: &'a BTreeMap<String, Value>,
    /// What the request's pre-request handlers set, for `request.variables.get`.
    pub variables: &'a BTreeMap<String, Value>,
}

pub(super) struct HandlersOutcome {
    pub checks: Vec<Check>,
    pub globals: BTreeMap<String, Value>,
    pub global_headers: Vec<(String, String)>,
    pub globals_set: Vec<String>,
    /// `client.log` and `console.log` lines of every handler that ran, the failing one included.
    pub logs: Vec<String>,
    pub error: Option<ResultError>,
}

pub(super) struct Source {
    pub code: String,
    pub path: PathBuf,
    pub first_line: usize,
    /// A handler file relative to the workspace, `/`-separated; `None` for inline handlers.
    file: Option<String>,
}

/// Loads `handlers` (response or pre-request handlers of one request); called before sending,
/// so a blocked or missing handler file stops the request (concept §12.1). Handler files are
/// shown relative to `workspace_root`.
pub(super) fn load_sources(
    parsed: &ParsedFile,
    handlers: &[Handler],
    trust: &Trust,
    workspace_root: &Path,
) -> Result<Vec<Source>, ResultError> {
    handlers
        .iter()
        .map(|handler| match &handler.kind {
            HandlerKind::Script { code } => Ok(Source {
                code: code.value.clone(),
                path: parsed.path.clone(),
                first_line: code.span.start.line,
                file: None,
            }),
            HandlerKind::File { path } => load_file(parsed, trust, &path.value, workspace_root),
        })
        .collect()
}

fn load_file(
    parsed: &ParsedFile,
    trust: &Trust,
    relative: &str,
    workspace_root: &Path,
) -> Result<Source, ResultError> {
    let dir = parsed.path.parent().unwrap_or(&trust.workspace_root);
    let path = dir.join(relative);
    let canonical = trusted_path(&path, &trust.workspace_root, trust.allow_outside_workspace)
        .map_err(|error| match error {
            PathError::Missing(error) => io_error(&path, &error),
            PathError::OutsideWorkspace => ResultError {
                kind: DiagnosticKind::PathOutsideWorkspace.code().to_owned(),
                message: format!(
                    "handler {} is outside the workspace; allow it with `--allow-outside-workspace`",
                    path.display()
                ),
                location: None,
                phase: None,
                script_location: None,
            },
        })?;
    let code = std::fs::read_to_string(&canonical).map_err(|error| io_error(&path, &error))?;
    Ok(Source {
        code,
        file: Some(super::files::relative(&canonical, workspace_root).replace('\\', "/")),
        path: canonical,
        first_line: 1,
    })
}

fn io_error(path: &Path, error: &std::io::Error) -> ResultError {
    let kind = if error.kind() == ErrorKind::NotFound {
        DiagnosticKind::MissingFile
    } else {
        DiagnosticKind::UnreadableFile
    };
    ResultError {
        kind: kind.code().to_owned(),
        message: format!("handler {}: {error}", path.display()),
        location: None,
        phase: None,
        script_location: None,
    }
}

/// Runs every response handler of the request in order; the first error stops the rest.
pub(super) fn run_handlers(
    run: &HandlerRun<'_>,
    sources: &[Source],
    globals: BTreeMap<String, Value>,
    global_headers: Vec<(String, String)>,
) -> HandlersOutcome {
    let before = globals.clone();
    let mut state = HandlersOutcome {
        checks: Vec::new(),
        globals,
        global_headers,
        globals_set: Vec::new(),
        logs: Vec::new(),
        error: None,
    };
    for source in sources {
        let outcome = execute(run, source, &state.globals, &state.global_headers);
        state.globals.clone_from(&outcome.globals);
        state.global_headers.clone_from(&outcome.global_headers);
        state.checks.extend(checks(&outcome));
        state.logs.extend(outcome.logs);
        if let Some(error) = outcome.error {
            state.error = Some(script_error(source, &error, ""));
            break;
        }
    }
    state.globals_set = changed(&before, &state.globals);
    state
}

/// The error of a failed handler, with the handler file when it is not inline; `prefix` says
/// which kind of handler it was.
pub(super) fn script_error(source: &Source, error: &ScriptError, prefix: &str) -> ResultError {
    ResultError {
        script_location: source.file.clone().map(|file| {
            Box::new(ScriptLocation {
                file,
                line: error.line,
            })
        }),
        ..ResultError::new(
            error.kind.code(),
            format!("{prefix}{}", located(&error.message, error.line)),
        )
    }
}

fn execute(
    run: &HandlerRun<'_>,
    source: &Source,
    globals: &BTreeMap<String, Value>,
    global_headers: &[(String, String)],
) -> HandlerOutcome {
    let input = HandlerInput {
        response: run.response,
        method: &run.sent.method,
        url: &run.sent.url,
        globals,
        global_headers,
        environment: run.environment,
        variables: run.variables,
        origin: HandlerOrigin {
            path: &source.path,
            first_line: source.first_line,
        },
        limits: Limits::default(),
    };
    run_response_handler(&source.code, &input)
}

fn checks(outcome: &HandlerOutcome) -> Vec<Check> {
    let tests = outcome.tests.iter().map(|test| Check {
        name: test.name.clone(),
        status: if test.passed() {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        message: test.failure.as_ref().map(|f| f.message.clone()),
        line: test.failure.as_ref().and_then(|f| f.line),
    });
    let asserts = outcome.assertion_failures.iter().map(|failure| Check {
        name: HANDLER_CHECK.to_owned(),
        status: CheckStatus::Failed,
        message: Some(failure.message.clone()),
        line: failure.line,
    });
    tests.chain(asserts).collect()
}

pub(super) fn changed(
    before: &BTreeMap<String, Value>,
    after: &BTreeMap<String, Value>,
) -> Vec<String> {
    after
        .iter()
        .filter(|(name, value)| before.get(*name) != Some(value))
        .map(|(name, _)| name.clone())
        .collect()
}

fn located(message: &str, line: Option<usize>) -> String {
    match line {
        Some(line) => format!("line {line}: {message}"),
        None => message.to_owned(),
    }
}
