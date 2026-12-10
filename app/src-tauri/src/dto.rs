//! Payloads in the shape of `app/src/lib/ipc/contract.ts`. Where relay-core already serializes
//! the contract shape (history entries, run events) its types are passed through unchanged.

use std::collections::BTreeMap;
use std::path::Path;

use relay_core::RequestStatus;
use relay_core::dialect::Dialect;
use relay_core::history::Entry;
use relay_core::workspace::{self, ByteSpan, OutlineDiagnostic};
use serde::{Deserialize, Serialize};

/// A rejected command; the promise rejects with this object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub kind: String,
    pub message: String,
}

impl CommandError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            message: message.into(),
        }
    }

    pub fn io(path: &Path, error: &std::io::Error) -> Self {
        Self::new(
            "usage.unreadable_file",
            format!("{}: {error}", path.display()),
        )
    }
}

/// A file a request refers to (`> checks.js`, `< ./body.json`), for reading only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferencedFile {
    /// Absolute, symlinks resolved.
    pub path: String,
    pub text: String,
    /// The file is longer than what `text` holds.
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub root: String,
    pub name: String,
    pub files: Vec<HttpFile>,
    pub environments: Vec<Environment>,
    pub env_files: Vec<EnvFile>,
    pub unprotected_private_env_files: Vec<String>,
}

/// An `http-client.env.json` or `http-client.private.env.json` below the root, for the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvFile {
    pub path: String,
    pub relative: String,
    pub kind: relay_core::workspace::EnvFileKind,
    pub gitignored: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LastRun {
    Passed,
    Failed,
    NotRun,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpFile {
    pub path: String,
    pub relative: String,
    pub read_only: bool,
    pub outside_root: bool,
    pub request_count: usize,
    pub last_run: LastRun,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Environment {
    pub name: String,
    pub production: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenedFile {
    pub path: String,
    pub text: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SaveResult {
    Saved {
        saved: bool,
        hash: String,
    },
    #[serde(rename_all = "camelCase")]
    Conflict {
        saved: bool,
        conflict: bool,
        disk_text: String,
        disk_hash: String,
    },
}

/// The contract's outline: the core's, with `status` reduced to `complete`/`incomplete`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOutline {
    pub path: String,
    pub request_count: usize,
    pub diagnostic_count: usize,
    pub requests: Vec<RequestOutline>,
    pub diagnostics: Vec<OutlineDiagnostic>,
    pub dialect: Dialect,
}

#[derive(Debug, Clone, Serialize)]
pub struct RequestOutline {
    pub index: usize,
    pub key: String,
    pub name: Option<String>,
    pub method: String,
    pub url: String,
    pub line: usize,
    pub span: ByteSpan,
    pub status: &'static str,
}

impl From<workspace::FileOutline> for FileOutline {
    fn from(outline: workspace::FileOutline) -> Self {
        Self {
            path: outline.path.display().to_string(),
            request_count: outline.request_count,
            diagnostic_count: outline.diagnostic_count,
            requests: outline
                .requests
                .into_iter()
                .map(|r| RequestOutline {
                    index: r.index,
                    key: r.key,
                    name: r.name,
                    method: r.method,
                    url: r.url,
                    line: r.line,
                    span: r.span,
                    status: status(r.status),
                })
                .collect(),
            diagnostics: outline.diagnostics,
            dialect: outline.dialect,
        }
    }
}

/// Only `Ready` can be sent; the contract does not tell unsupported from invalid.
fn status(status: RequestStatus) -> &'static str {
    match status {
        RequestStatus::Ready => "complete",
        RequestStatus::Unsupported | RequestStatus::Invalid => "incomplete",
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendRequest {
    pub path: String,
    pub index: usize,
    pub text: String,
    pub environment: Option<String>,
    pub confirmed_production: bool,
    /// Values for missing variables, for this send only; they are never stored.
    #[serde(default)]
    pub once_values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPaths {
    pub paths: Vec<String>,
    pub environment: Option<String>,
    pub confirmed_production: bool,
    /// Only these result ids, in plan order ("re-run failed").
    #[serde(default)]
    pub requests: Option<Vec<String>>,
    /// Stop after the first request that does not pass (`relay run --bail`).
    #[serde(default)]
    pub bail: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartError {
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writing_methods: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_variables: Option<Vec<String>>,
}

impl StartError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            message: message.into(),
            writing_methods: None,
            missing_variables: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum StartResult {
    #[serde(rename_all = "camelCase")]
    Started {
        started: bool,
        run_id: String,
    },
    Refused {
        started: bool,
        error: StartError,
    },
}

impl StartResult {
    pub fn started(run_id: String) -> Self {
        Self::Started {
            started: true,
            run_id,
        }
    }

    pub fn refused(error: StartError) -> Self {
        Self::Refused {
            started: false,
            error,
        }
    }
}

impl From<StartError> for StartResult {
    fn from(error: StartError) -> Self {
        Self::refused(error)
    }
}

/// Oldest first, so `entries[i]` is position `i + 1` and the newest is `m / m`.
#[derive(Debug, Clone, Serialize)]
pub struct History {
    pub key: String,
    pub entries: Vec<Entry>,
}

/// A watcher event in the contract's `WorkspaceEvent` shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WorkspaceEvent {
    Created { path: String },
    Changed { path: String },
    Removed { path: String },
    Renamed { from: String, to: String },
    EnvChanged { path: String },
    Rescan,
}

impl WorkspaceEvent {
    /// The view's shape of a watcher event; `None` for spec documents, which the app handles
    /// itself (`commands::spec::document_changed`).
    pub fn from_watch(event: workspace::WatchEvent) -> Option<Self> {
        use workspace::WatchEvent as W;
        let text = |path: &Path| path.display().to_string();
        Some(match event {
            W::Created(path) => Self::Created { path: text(&path) },
            W::Changed(path) => Self::Changed { path: text(&path) },
            W::Removed(path) => Self::Removed { path: text(&path) },
            W::Renamed { from, to } => Self::Renamed {
                from: text(&from),
                to: text(&to),
            },
            W::EnvChanged(path) => Self::EnvChanged { path: text(&path) },
            W::Rescan => Self::Rescan,
            W::DocumentChanged(_) => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn start_results_serialize_in_the_contract_shape() {
        let refused = StartResult::refused(StartError {
            writing_methods: Some(vec!["POST".to_owned()]),
            ..StartError::new("usage.production_confirmation_required", "confirm")
        });
        assert_eq!(
            serde_json::to_value(refused).expect("json"),
            json!({"started": false, "error": {"kind": "usage.production_confirmation_required", "message": "confirm", "writingMethods": ["POST"]}})
        );
        assert_eq!(
            serde_json::to_value(StartResult::started("run-1".to_owned())).expect("json"),
            json!({"started": true, "runId": "run-1"})
        );
    }

    #[test]
    fn outline_status_is_reduced_to_complete_or_incomplete() {
        let text = "GET http://h/a\n\n###\nGET http://h/b\n{% open\n";
        let outline = FileOutline::from(workspace::outline(Path::new("a.http"), text));
        let json = serde_json::to_value(outline).expect("json");
        assert_eq!(json["requests"][0]["status"], "complete");
        assert_eq!(json["requests"][1]["status"], "incomplete");
        assert_eq!(json["diagnostics"][0]["severity"], "error");
        assert_eq!(json["dialect"], "jetBrains");
    }

    #[test]
    fn outline_carries_the_dialect_and_hint_severity() {
        let text = "# @note\nGET http://h/{{$guid}}\n\n?? status == 200\n";
        let outline = FileOutline::from(workspace::outline(Path::new("a.http"), text));
        let json = serde_json::to_value(outline).expect("json");
        assert_eq!(json["dialect"], "mixed");
        assert_eq!(json["diagnostics"][0]["kind"], "dialect.rest_client.note");
        assert_eq!(json["diagnostics"][0]["severity"], "hint");
    }

    #[test]
    fn send_requests_take_once_values_when_given() {
        let base = json!({"path": "/w/a.http", "index": 1, "text": "", "environment": null, "confirmedProduction": false});
        let without: SendRequest = serde_json::from_value(base.clone()).expect("without");
        let mut given = base;
        given["onceValues"] = json!({"token": "abc"});
        let with: SendRequest = serde_json::from_value(given).expect("with");
        assert!(without.once_values.is_empty());
        assert_eq!(
            with.once_values.get("token").map(String::as_str),
            Some("abc")
        );
    }

    #[test]
    fn run_paths_take_requests_and_bail_when_given() {
        let base = json!({"paths": ["/w"], "environment": null, "confirmedProduction": false});
        let without: RunPaths = serde_json::from_value(base.clone()).expect("without");
        let mut given = base;
        given["requests"] = json!(["a.http#One"]);
        given["bail"] = json!(true);
        let with: RunPaths = serde_json::from_value(given).expect("with");
        assert_eq!(without.requests, None);
        assert!(!without.bail);
        assert_eq!(with.requests, Some(vec!["a.http#One".to_owned()]));
        assert!(with.bail);
    }

    #[test]
    fn save_conflicts_serialize_with_disk_text() {
        let conflict = SaveResult::Conflict {
            saved: false,
            conflict: true,
            disk_text: "x".to_owned(),
            disk_hash: "h".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(conflict).expect("json"),
            json!({"saved": false, "conflict": true, "diskText": "x", "diskHash": "h"})
        );
    }
}
