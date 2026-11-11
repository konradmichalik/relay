use serde_json::{Value, json};

use super::model::{Check, CheckStatus, Outcome, RequestResult, RunSummary, exit_code};
use super::timestamp::rfc3339;

pub const SCHEMA_VERSION: u32 = 1;

/// Machine-readable report, contract in `docs/output-schema.md`.
#[must_use]
pub fn to_json(summary: &RunSummary) -> Value {
    let code = exit_code(summary);
    json!({
        "schemaVersion": SCHEMA_VERSION,
        "tool": { "name": "relay", "version": summary.tool_version },
        "run": {
            "startedAt": rfc3339(summary.started_at),
            "durationMs": millis(summary.duration),
            "environment": summary.environment,
            "workspace": summary.workspace.display().to_string(),
            "status": if code == 0 { "passed" } else { "failed" },
            "exitCode": code,
            "counts": counts(summary),
        },
        "results": summary.results.iter().map(result_json).collect::<Vec<_>>(),
    })
}

fn counts(summary: &RunSummary) -> Value {
    let count = |wanted: fn(Outcome) -> bool| {
        summary
            .results
            .iter()
            .filter(|r| wanted(r.outcome()))
            .count()
    };
    json!({
        "requests": summary.results.len(),
        "passed": count(|o| o == Outcome::Passed),
        "failed": count(|o| o == Outcome::Failed),
        "skipped": 0,
        "errors": count(|o| o >= Outcome::TransportError),
    })
}

/// One entry of `results`, also the payload of the `requestFinished` event.
pub(crate) fn result_json(result: &RequestResult) -> Value {
    json!({
        "id": result.id,
        "file": result.file.display().to_string(),
        "line": result.line,
        "name": result.name,
        "request": result.request.as_ref().map(|r| json!({ "method": r.method, "url": r.url })),
        "response": result.response.as_ref().map(|r| json!({
            "status": r.status,
            "durationMs": millis(r.duration),
            "sizeBytes": r.size_bytes,
        })),
        "checks": result.checks.iter().map(check_json).collect::<Vec<_>>(),
        "globalsSet": result.globals_set,
        "warnings": result.warnings.iter().map(|w| json!({
            "kind": w.kind,
            "message": w.message,
            "line": w.line,
        })).collect::<Vec<_>>(),
        "error": result.error.as_ref().map(|e| json!({ "kind": e.kind, "message": e.message })),
    })
}

pub(crate) fn check_json(check: &Check) -> Value {
    json!({
        "name": check.name,
        "status": match check.status {
            CheckStatus::Passed => "passed",
            CheckStatus::Failed => "failed",
        },
        "message": check.message,
        "line": check.line,
    })
}

pub(crate) fn millis(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
