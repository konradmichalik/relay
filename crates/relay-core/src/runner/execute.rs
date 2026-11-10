use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

use super::handlers::{HandlerRun, Source, load_sources, run_handlers};
use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use crate::engine::Engine;
use crate::report::{RequestInfo, RequestResult, ResponseInfo, ResultError, ResultWarning};
use crate::resolve::{ResolveContext, Resolved, resolve};
use crate::syntax::{ParsedFile, Request, RequestStatus};

pub(super) struct FileContext<'a> {
    pub parsed: &'a ParsedFile,
    pub display: &'a str,
}

/// Resolves, sends and checks one request; returns its result and the globals afterwards.
pub(super) async fn run_request<E: Engine>(
    engine: &E,
    file: &FileContext<'_>,
    request: &Request,
    ctx: &ResolveContext,
) -> (RequestResult, BTreeMap<String, Value>) {
    let mut result = empty_result(file, request);
    let globals = ctx.globals.clone();
    let (resolved, sources) = match prepare(file, request, ctx) {
        Ok(prepared) => prepared,
        Err(error) => {
            result.error = Some(error);
            return (result, globals);
        }
    };
    result.warnings = resolved.warnings.iter().map(warning).collect();
    let sent = &resolved.request;
    result.request = Some(RequestInfo {
        method: sent.method.clone(),
        url: sent.url.clone(),
    });
    let response = match engine.send(sent).await {
        Ok(response) => response,
        Err(error) => {
            result.error = Some(ResultError {
                kind: error.kind.code().to_owned(),
                message: error.message.clone(),
            });
            return (result, globals);
        }
    };
    result.response = Some(ResponseInfo {
        status: response.status,
        duration: response.timings.total,
        size_bytes: response.body.len(),
    });
    let run = HandlerRun {
        sent,
        response: &response,
    };
    let outcome = run_handlers(&run, &sources, globals);
    result.checks = outcome.checks;
    result.globals_set = outcome.globals_set;
    result.error = outcome.error;
    (result, outcome.globals)
}

/// Everything that can fail before the request is sent.
fn prepare(
    file: &FileContext<'_>,
    request: &Request,
    ctx: &ResolveContext,
) -> Result<(Resolved, Vec<Source>), ResultError> {
    if let Some(diagnostic) = parse_error(file.parsed, request) {
        return Err(diagnostic_error(diagnostic));
    }
    let resolved = resolve(file.parsed, request, ctx).map_err(|d| first_error(&d))?;
    let sources = load_sources(file.parsed, request, &ctx.trust)?;
    Ok((resolved, sources))
}

/// A parse error that belongs to no request, e.g. a block without a request line.
pub(super) fn orphan_result(file: &FileContext<'_>, diagnostic: &Diagnostic) -> RequestResult {
    let line = diagnostic.span.start.line;
    RequestResult {
        id: format!("{}#line:{line}", file.display),
        file: PathBuf::from(file.display),
        line,
        name: None,
        request: None,
        response: None,
        checks: Vec::new(),
        globals_set: Vec::new(),
        warnings: Vec::new(),
        error: Some(diagnostic_error(diagnostic)),
    }
}

fn empty_result(file: &FileContext<'_>, request: &Request) -> RequestResult {
    RequestResult {
        id: format!("{}#{}", file.display, request.key.trim_start_matches('#')),
        file: PathBuf::from(file.display),
        line: request.url.span.start.line,
        name: request
            .name
            .as_ref()
            .or(request.title.as_ref())
            .map(|n| n.value.clone()),
        request: None,
        response: None,
        checks: Vec::new(),
        globals_set: Vec::new(),
        warnings: Vec::new(),
        error: None,
    }
}

/// The parser marks a request `Invalid` because of an error inside its block.
fn parse_error<'a>(parsed: &'a ParsedFile, request: &Request) -> Option<&'a Diagnostic> {
    if request.status != RequestStatus::Invalid {
        return None;
    }
    let block = request.span.range();
    parsed
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error && block.contains(&d.span.start.offset))
}

/// `resolve` reports at least one diagnostic; the fallback only avoids a panic.
fn first_error(diagnostics: &[Diagnostic]) -> ResultError {
    diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
        .or_else(|| diagnostics.first())
        .map_or_else(
            || ResultError {
                kind: DiagnosticKind::RequestInvalid.code().to_owned(),
                message: "request could not be resolved".to_owned(),
            },
            diagnostic_error,
        )
}

fn diagnostic_error(diagnostic: &Diagnostic) -> ResultError {
    ResultError {
        kind: diagnostic.kind.code().to_owned(),
        message: format!(
            "line {}: {}",
            diagnostic.span.start.line, diagnostic.message
        ),
    }
}

fn warning(diagnostic: &Diagnostic) -> ResultWarning {
    ResultWarning {
        kind: diagnostic.kind.code().to_owned(),
        message: diagnostic.message.clone(),
        line: diagnostic.span.start.line,
    }
}
