//! Turns the prelude's JSON report into a [`HandlerOutcome`] and maps
//! script lines to lines of the origin file.

use serde_json::Value;

use super::runtime::Job;
use super::{CheckFailure, Globals, HandlerOutcome, ScriptError, ScriptErrorKind, TestResult};

/// What the prelude reports after the event loop has settled.
pub(super) struct Report {
    done: bool,
    tests: Vec<(String, Option<Failure>)>,
    logs: Vec<String>,
    body_failure: Option<Failure>,
    unsupported: Option<Failure>,
    globals: Globals,
    variables: Globals,
    headers: Vec<(String, String)>,
}

struct Failure {
    kind: String,
    message: String,
    line: Option<usize>,
}

impl Report {
    pub(super) fn parse(json: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let tests = array(&value, "tests")
            .iter()
            .map(|test| (text(test, "name"), failure(test.get("failure"))))
            .collect();
        let logs = array(&value, "logs")
            .iter()
            .map(|log| text(log, ""))
            .collect();
        let record = |key: &str| -> Globals {
            value
                .get(key)
                .and_then(Value::as_object)
                .map(|map| map.clone().into_iter().collect())
                .unwrap_or_default()
        };
        let headers = array(&value, "headers")
            .iter()
            .filter_map(|pair| Some((pair.get(0)?.as_str()?, pair.get(1)?.as_str()?)))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        Ok(Self {
            done: value.get("done").and_then(Value::as_bool).unwrap_or(false),
            tests,
            logs,
            body_failure: failure(value.get("bodyFailure")),
            unsupported: failure(value.get("unsupported")),
            globals: record("globals"),
            variables: record("variables"),
            headers,
        })
    }
}

fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// `key` empty reads `value` itself.
fn text(value: &Value, key: &str) -> String {
    let field = if key.is_empty() {
        Some(value)
    } else {
        value.get(key)
    };
    field.and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn failure(value: Option<&Value>) -> Option<Failure> {
    let value = value.filter(|v| v.is_object())?;
    Some(Failure {
        kind: text(value, "kind"),
        message: text(value, "message"),
        line: value
            .get("line")
            .and_then(Value::as_u64)
            .and_then(|line| usize::try_from(line).ok()),
    })
}

pub(super) fn into_outcome(report: Report, input: &Job<'_>) -> HandlerOutcome {
    let to_origin = |line: Option<usize>| line.map(|l| input.first_line + l.saturating_sub(1));
    let check = |failure: &Failure| CheckFailure {
        message: failure.message.clone(),
        line: to_origin(failure.line),
    };
    let tests = report
        .tests
        .iter()
        .map(|(name, failure)| TestResult {
            name: name.clone(),
            failure: failure.as_ref().map(check),
        })
        .collect();
    let exited = report
        .body_failure
        .as_ref()
        .is_some_and(|failure| failure.kind == "exit");
    let (assertion_failures, mut error) = match &report.body_failure {
        Some(failure) if failure.kind == "assert" => (vec![check(failure)], None),
        Some(failure) if failure.kind == "exit" => (Vec::new(), None),
        Some(failure) => (
            Vec::new(),
            Some(script_error(failure, to_origin(failure.line))),
        ),
        None => (Vec::new(), None),
    };
    if let Some(unsupported) = &report.unsupported {
        error = Some(script_error(unsupported, to_origin(unsupported.line)));
    }
    if !report.done && error.is_none() {
        error = Some(ScriptError {
            kind: ScriptErrorKind::Exception,
            message: "the handler awaits a promise that never settles".to_owned(),
            line: None,
        });
    }
    let failed = exited || error.is_some() || !assertion_failures.is_empty();
    HandlerOutcome {
        tests,
        assertion_failures,
        logs: report.logs,
        globals: if failed {
            input.globals.clone()
        } else {
            report.globals
        },
        variables: if failed {
            input.variables.clone()
        } else {
            report.variables
        },
        error,
        global_headers: report.headers,
    }
}

fn script_error(failure: &Failure, line: Option<usize>) -> ScriptError {
    let kind = if failure.kind == "unsupported" {
        ScriptErrorKind::UnsupportedApi
    } else {
        ScriptErrorKind::Exception
    };
    ScriptError {
        kind,
        message: failure.message.clone(),
        line,
    }
}

pub(super) fn timeout_outcome(input: &Job<'_>) -> HandlerOutcome {
    HandlerOutcome {
        globals: input.globals.clone(),
        global_headers: input.global_headers.to_vec(),
        error: Some(ScriptError {
            kind: ScriptErrorKind::Timeout,
            message: format!(
                "the handler exceeded the time limit of {} ms",
                input.limits.time.as_millis()
            ),
            line: None,
        }),
        ..HandlerOutcome::default()
    }
}

pub(super) fn memory_outcome(outcome: HandlerOutcome, input: &Job<'_>) -> HandlerOutcome {
    HandlerOutcome {
        globals: input.globals.clone(),
        variables: input.variables.clone(),
        error: Some(ScriptError {
            kind: ScriptErrorKind::Exception,
            message: format!(
                "out of memory: the handler exceeded the memory limit of {} KiB",
                input.limits.memory_bytes / 1024
            ),
            line: outcome.error.as_ref().and_then(|error| error.line),
        }),
        ..outcome
    }
}
