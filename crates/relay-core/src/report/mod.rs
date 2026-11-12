//! Run results and their output formats: JSON (`schemaVersion` 1) and `JUnit` XML.

pub(crate) mod json;
mod junit;
mod model;
mod timestamp;

pub use json::{SCHEMA_VERSION, to_json};
pub use junit::to_junit;
pub use model::{
    Check, CheckStatus, Exchange, LoggedBody, Outcome, RequestInfo, RequestResult, ResponseInfo,
    ResultError, ResultWarning, RunSummary, ScriptLocation, ScriptLog, ScriptPhase, exit_code,
};
