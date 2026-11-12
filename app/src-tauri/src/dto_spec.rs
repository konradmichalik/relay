//! The spec shapes of the IPC contract (milestone M5, `app/src/lib/ipc/spec-contract.ts`). Kept
//! apart from `dto.rs` so the M6 checks add their own types next to these.

use relay_core::spec::{Example, ParameterLocation, SpecVersion};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SpecSource {
    File { path: String, relative: String },
    Remote { url: String, loaded_at: Option<u64> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecProblem {
    pub code: &'static str,
    pub severity: ProblemSeverity,
    pub message: String,
    pub file: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecState {
    Ready,
    Invalid,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecSummary {
    pub id: String,
    pub source: SpecSource,
    pub state: SpecState,
    pub title: Option<String>,
    pub version: Option<SpecVersion>,
    pub api_version: Option<String>,
    pub operation_count: usize,
    pub problems: Vec<SpecProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecEndpoint {
    pub spec_id: String,
    pub method: String,
    pub path: String,
    pub summary: Option<String>,
    pub operation_id: Option<String>,
    pub deprecated: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpecCoverageQuery {
    pub environment: Option<String>,
}

/// "N of M endpoints have requests" over every ready spec, and the operations without one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpecCoverage {
    pub covered: usize,
    pub total: usize,
    pub uncovered: Vec<SpecEndpoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecOverview {
    pub specs: Vec<SpecSummary>,
    pub endpoints: Vec<SpecEndpoint>,
    pub indexing: bool,
}

/// Names an operation across reloads of its spec; also stored as a remembered choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationRef {
    pub spec_id: String,
    pub method: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecMatchQuery {
    pub path: String,
    pub text: String,
    pub environment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSpecMatch {
    pub index: usize,
    pub key: String,
    #[serde(flatten)]
    pub result: MatchResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MatchResult {
    Matched {
        operation: SpecEndpoint,
        chosen: bool,
        candidates: Vec<SpecEndpoint>,
    },
    Ambiguous {
        candidates: Vec<SpecEndpoint>,
    },
    NotInSpec {
        methods: Vec<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationChoice {
    pub path: String,
    pub key: String,
    pub operation: Option<OperationRef>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecMediaType {
    pub media_type: String,
    pub schema: Option<Value>,
    pub schema_name: Option<String>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecParameter {
    pub name: String,
    #[serde(rename = "in")]
    pub location: ParameterLocation,
    pub required: bool,
    pub deprecated: bool,
    pub description: Option<String>,
    pub schema: Option<Value>,
    #[serde(rename = "enum")]
    pub enum_values: Vec<Value>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecRequestBody {
    pub required: bool,
    pub description: Option<String>,
    pub content: Vec<SpecMediaType>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecResponse {
    pub status: String,
    pub description: Option<String>,
    pub content: Vec<SpecMediaType>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecLocation {
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationDocs {
    #[serde(flatten)]
    pub endpoint: SpecEndpoint,
    pub spec_title: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub parameters: Vec<SpecParameter>,
    pub request_body: Option<SpecRequestBody>,
    pub responses: Vec<SpecResponse>,
    pub location: Option<SpecLocation>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskServerQuery {
    pub path: Option<String>,
    pub text: Option<String>,
    pub environment: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskServerResult {
    pub origin: String,
    pub tried: Vec<String>,
    pub found: Option<String>,
    pub spec: Option<SpecSummary>,
}

/// Payload of the `spec-event` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SpecEvent {
    SpecsChanged,
}
