//! What a run reports while it goes (`docs/implementation.md` §4): the CLI can ignore it, the app
//! forwards each event over a Tauri channel. Every text in an event is masked like the JSON report.

use std::time::Duration;

use serde::{Serialize, Serializer};

use crate::engine::Phase;
use crate::exchange::{Redirect, Timings};
use crate::report::json::{check_json, millis, result_json};
use crate::report::{Check, RequestResult, RunSummary, to_json};

/// Receives the events of a run in order; `Send` so the run future can move between threads.
pub type EventSink<'a> = &'a mut (dyn FnMut(RunEvent) + Send);

/// One step of a run. Serialized with a `type` tag and camelCase names.
///
/// Order per request: `requestStarted`, `requestPhase` per phase entered on the wire (again for
/// every redirect hop), `responseReceived` (only when a response arrived), `checkResult` per
/// check, `globalSet` per name, `requestFinished`. Requests skipped because
/// of cancel or `--bail` get no events; the run ends with `runFinished` in every case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RunEvent {
    /// Everything that will produce a result, in run order.
    RunStarted {
        requests: Vec<PlannedRequest>,
    },
    RequestStarted {
        request: PlannedRequest,
    },
    /// The request entered `phase`; serialized as [`Phase::name`].
    RequestPhase {
        id: String,
        phase: Phase,
    },
    ResponseReceived {
        id: String,
        response: Box<ReceivedResponse>,
    },
    CheckResult {
        id: String,
        #[serde(serialize_with = "ser_check")]
        check: Check,
    },
    /// The value is left out: a script may copy a secret into a global.
    GlobalSet {
        id: String,
        name: String,
    },
    RequestFinished {
        #[serde(serialize_with = "ser_result")]
        result: Box<RequestResult>,
    },
    /// Payload is the full JSON report (`docs/output-schema.md`).
    RunFinished {
        #[serde(serialize_with = "ser_summary")]
        summary: Box<RunSummary>,
    },
}

/// A request (or a parse error outside any request) as it appears in the results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedRequest {
    /// Same as [`RequestResult::id`].
    pub id: String,
    /// Relative to the workspace root.
    pub file: String,
    pub line: usize,
    pub name: Option<String>,
    /// Upper case as written (`GET` for a URL-only request); `None` for a parse error.
    pub method: Option<String>,
}

/// The response as received, private values masked unless the run shows secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceivedResponse {
    pub status: u16,
    #[serde(rename = "durationMs", serialize_with = "ser_millis")]
    pub duration: Duration,
    /// Size of the body as received, before masking.
    pub size_bytes: usize,
    #[serde(serialize_with = "ser_timings")]
    pub timings: Timings,
    /// Lowercased names in received order.
    pub headers: Vec<(String, String)>,
    /// Redirects followed before this response, URLs masked like the request URL.
    pub redirects: Vec<Redirect>,
    /// Body bytes; UTF-8 bodies are masked, binary ones kept as received. Not serialized: the
    /// app hands bodies to its view through its own protocol, not through the event channel.
    #[serde(skip)]
    pub body: Vec<u8>,
}

fn ser_check<S: Serializer>(check: &Check, serializer: S) -> Result<S::Ok, S::Error> {
    check_json(check).serialize(serializer)
}

fn ser_result<S: Serializer>(result: &RequestResult, serializer: S) -> Result<S::Ok, S::Error> {
    result_json(result).serialize(serializer)
}

fn ser_summary<S: Serializer>(summary: &RunSummary, serializer: S) -> Result<S::Ok, S::Error> {
    to_json(summary).serialize(serializer)
}

fn ser_millis<S: Serializer>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u64(millis(*duration))
}

/// Phases in milliseconds; a phase that did not happen is `null`.
fn ser_timings<S: Serializer>(timings: &Timings, serializer: S) -> Result<S::Ok, S::Error> {
    let ms = |phase: Option<Duration>| phase.map(millis);
    serde_json::json!({
        "dnsMs": ms(timings.dns),
        "connectMs": ms(timings.connect),
        "tlsMs": ms(timings.tls),
        "firstByteMs": ms(timings.first_byte),
        "downloadMs": ms(timings.download),
        "totalMs": millis(timings.total),
    })
    .serialize(serializer)
}

/// The events that follow a finished request: its checks, its globals, then the result.
pub(super) fn emit_finished(events: EventSink<'_>, result: RequestResult) {
    for check in &result.checks {
        events(RunEvent::CheckResult {
            id: result.id.clone(),
            check: check.clone(),
        });
    }
    for name in &result.globals_set {
        events(RunEvent::GlobalSet {
            id: result.id.clone(),
            name: name.clone(),
        });
    }
    events(RunEvent::RequestFinished {
        result: Box::new(result),
    });
}
