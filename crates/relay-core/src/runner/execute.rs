use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

use super::handlers::{HandlerRun, Source, load_sources, run_handlers};
use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use crate::engine::{CookieJar, Engine};
use crate::env::EnvSet;
use crate::exchange::ResolvedRequest;
use crate::report::{Check, RequestInfo, RequestResult, ResponseInfo, ResultError, ResultWarning};
use crate::resolve::{Masker, ResolveContext, Resolved, resolve};
use crate::syntax::{ParsedFile, Request, RequestStatus};

pub(super) struct FileContext<'a> {
    pub parsed: &'a ParsedFile,
    pub display: &'a str,
    pub show_secrets: bool,
    /// Values of the selected environment, for `request.environment.get`.
    pub environment: &'a BTreeMap<String, Value>,
}

/// What a request leaves behind for the later requests of the run, across files.
#[derive(Default)]
pub(super) struct Session {
    pub globals: BTreeMap<String, Value>,
    pub global_headers: Vec<(String, String)>,
    pub jar: CookieJar,
}

/// Effective environment values: private wins over public, as in variable lookup.
pub(super) fn environment_values(env: &EnvSet) -> BTreeMap<String, Value> {
    env.public
        .iter()
        .chain(&env.private)
        .map(|(name, variable)| (name.clone(), variable.value.clone()))
        .collect()
}

/// Resolves, sends and checks one request; what it leaves behind goes into `session`.
pub(super) async fn run_request<E: Engine>(
    engine: &E,
    file: &FileContext<'_>,
    request: &Request,
    ctx: &ResolveContext,
    session: &mut Session,
) -> RequestResult {
    let mut result = empty_result(file, request);
    let (resolved, sources) = match prepare(file, request, ctx) {
        Ok(prepared) => prepared,
        Err(error) => {
            result.error = Some(error);
            return result;
        }
    };
    let masker = if file.show_secrets {
        Masker::default()
    } else {
        Masker::new(&resolved.secrets)
    };
    let result = send(engine, result, &resolved, &sources, file, session).await;
    masked(result, &masker)
}

/// Sends the resolved request and runs its handlers.
async fn send<E: Engine>(
    engine: &E,
    mut result: RequestResult,
    resolved: &Resolved,
    sources: &[Source],
    file: &FileContext<'_>,
    session: &mut Session,
) -> RequestResult {
    result.warnings = resolved.warnings.iter().map(warning).collect();
    let sent = with_global_headers(&resolved.request, &session.global_headers);
    result.request = Some(RequestInfo {
        method: sent.method.clone(),
        url: sent.url.clone(),
    });
    let response = match engine.send_with_jar(&sent, &mut session.jar).await {
        Ok(response) => response,
        Err(error) => {
            result.error = Some(ResultError {
                kind: error.kind.code().to_owned(),
                message: error.message.clone(),
            });
            return result;
        }
    };
    result.response = Some(ResponseInfo {
        status: response.status,
        duration: response.timings.total,
        size_bytes: response.body.len(),
    });
    let run = HandlerRun {
        sent: &sent,
        response: &response,
        environment: file.environment,
    };
    let outcome = run_handlers(
        &run,
        sources,
        session.globals.clone(),
        session.global_headers.clone(),
    );
    session.globals = outcome.globals;
    session.global_headers = outcome.global_headers;
    result.checks = outcome.checks;
    result.globals_set = outcome.globals_set;
    result.error = outcome.error;
    result
}

/// Adds the `client.global.headers` the request does not set itself (any case), after its own.
fn with_global_headers(request: &ResolvedRequest, global: &[(String, String)]) -> ResolvedRequest {
    let own = |name: &str| {
        request
            .headers
            .iter()
            .any(|(given, _)| given.eq_ignore_ascii_case(name))
    };
    let added = global.iter().filter(|(name, _)| !own(name)).cloned();
    ResolvedRequest {
        headers: request.headers.iter().cloned().chain(added).collect(),
        ..request.clone()
    }
}

/// Private values out of every text of the result that can carry them.
fn masked(result: RequestResult, masker: &Masker) -> RequestResult {
    RequestResult {
        request: result.request.map(|request| RequestInfo {
            url: masker.apply(&request.url),
            ..request
        }),
        checks: result
            .checks
            .into_iter()
            .map(|check| Check {
                message: check.message.map(|m| masker.apply(&m)),
                ..check
            })
            .collect(),
        warnings: result
            .warnings
            .into_iter()
            .map(|warning| ResultWarning {
                message: masker.apply(&warning.message),
                ..warning
            })
            .collect(),
        error: result.error.map(|error| ResultError {
            message: masker.apply(&error.message),
            ..error
        }),
        ..result
    }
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
