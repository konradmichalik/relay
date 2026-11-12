use std::collections::BTreeSet;
use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::HistoryStore;
use crate::engine::Phase;
use crate::exchange::Redirect;
use crate::report::json::millis;
use crate::report::{Check, RequestResult, ScriptLocation};
use crate::runner::{ReceivedResponse, RunEvent};

/// One sent request and what came back, as handed to [`HistoryStore::append`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub timestamp: SystemTime,
    pub environment: Option<String>,
    pub method: String,
    /// Masked like the JSON report.
    pub url: String,
    /// `None` when no response arrived (transport error).
    pub status: Option<u16>,
    pub duration: Option<Duration>,
    /// Size of the body as received.
    pub size_bytes: Option<usize>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub checks: Vec<Check>,
    pub error: Option<StoredError>,
    /// Redirects followed before the response, masked like `url`.
    pub redirects: Vec<Redirect>,
}

impl Record {
    /// The record of a finished request, or `None` when nothing was sent (parse or resolve
    /// error). Everything comes from the run's events, so it is masked as they are.
    #[must_use]
    pub fn new(
        environment: Option<String>,
        result: &RequestResult,
        response: Option<ReceivedResponse>,
    ) -> Option<Self> {
        let request = result.request.as_ref()?;
        let (headers, body, redirects) = response
            .map(|response| (response.headers, response.body, response.redirects))
            .unwrap_or_default();
        Some(Self {
            timestamp: SystemTime::now(),
            environment,
            method: request.method.clone(),
            url: request.url.clone(),
            status: result.response.as_ref().map(|r| r.status),
            duration: result.response.as_ref().map(|r| r.duration),
            size_bytes: result.response.as_ref().map(|r| r.size_bytes),
            headers,
            body,
            checks: result.checks.clone(),
            error: result.error.as_ref().map(|error| StoredError {
                kind: error.kind.clone(),
                message: error.message.clone(),
                phase: error.phase,
                location: error.script_location.as_deref().cloned(),
            }),
            redirects,
        })
    }
}

/// A stored response without its body, as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Names the body file next to the index.
    pub id: String,
    /// Milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
    pub environment: Option<String>,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub duration_ms: Option<u64>,
    pub size_bytes: Option<usize>,
    pub headers: Vec<(String, String)>,
    /// The stored body stops at the store's body limit.
    pub body_truncated: bool,
    pub checks: Vec<Check>,
    pub error: Option<StoredError>,
    /// Missing in entries stored before redirects were recorded.
    #[serde(default)]
    pub redirects: Vec<Redirect>,
}

impl Entry {
    pub(super) fn new(id: String, record: &Record, body_truncated: bool) -> Self {
        Self {
            id,
            timestamp_ms: millis(
                record
                    .timestamp
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default(),
            ),
            environment: record.environment.clone(),
            method: record.method.clone(),
            url: record.url.clone(),
            status: record.status,
            duration_ms: record.duration.map(millis),
            size_bytes: record.size_bytes,
            headers: record.headers.clone(),
            body_truncated,
            checks: record.checks.clone(),
            error: record.error.clone(),
            redirects: record.redirects.clone(),
        }
    }
}

/// Serialized like `error` in the JSON report: `phase` and `location` only when known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredError {
    pub kind: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    /// A handler file and line, for `script.*` errors of a `> handler.js`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<ScriptLocation>,
}

/// An entry with its position, `position` of `total` with 1 as the newest (`‹ n / m ›`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub position: usize,
    pub total: usize,
    pub entry: Entry,
}

/// An entry with its stored body bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredResponse {
    pub entry: Entry,
    pub body: Vec<u8>,
}

/// Turns the events of a run into history entries keyed by result id
/// (`<file relative to the workspace>#<request key>`).
pub struct Recorder<'a> {
    store: &'a HistoryStore,
    environment: Option<String>,
    response: Option<ReceivedResponse>,
    skipped: BTreeSet<String>,
}

impl<'a> Recorder<'a> {
    #[must_use]
    pub fn new(store: &'a HistoryStore, environment: Option<String>) -> Self {
        Self {
            store,
            environment,
            response: None,
            skipped: BTreeSet::new(),
        }
    }

    /// Leaves the requests with these result ids out of history (`# @no-log`, see
    /// [`crate::runner::Plan::no_log_ids`]).
    #[must_use]
    pub fn skipping(self, ids: BTreeSet<String>) -> Self {
        Self {
            skipped: ids,
            ..self
        }
    }

    /// Feed every event of a run in order; appends when a sent request finishes.
    pub fn observe(&mut self, event: &RunEvent) -> io::Result<()> {
        match event {
            RunEvent::ResponseReceived { response, .. } => {
                self.response = Some(ReceivedResponse::clone(response));
            }
            RunEvent::RequestFinished { result } => {
                let response = self.response.take();
                if self.skipped.contains(&result.id) {
                    return Ok(());
                }
                if let Some(record) = Record::new(self.environment.clone(), result, response) {
                    self.store.append(&result.id, &record)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
