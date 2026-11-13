use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::capture::{Capture, capture, received};
use super::events::{EventSink, PlannedRequest, RunEvent};
use super::handlers::{HandlerRun, Source, changed, load_sources, run_handlers};
use super::pre_request::{self, Shared};
use super::redirect::{self, Target};
use super::schema;
use crate::auth::TokenCache;
use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use crate::engine::{CookieJar, Engine};
use crate::env::EnvSet;
use crate::exchange::ResolvedRequest;
use crate::report::{
    Check, RequestInfo, RequestResult, ResponseInfo, ResultError, ResultWarning, ScriptLog,
    ScriptPhase,
};
use crate::resolve::{Masker, ResolveContext, Resolved, resolve};
use crate::spec::Spec;
use crate::syntax::{ParsedFile, Request, RequestStatus};

pub(super) struct FileContext<'a> {
    pub parsed: &'a ParsedFile,
    /// Base for displayed paths, as [`super::RunOptions::workspace_root`].
    pub workspace_root: &'a Path,
    pub display: &'a str,
    pub show_secrets: bool,
    pub capture: Capture,
    /// Values of the selected environment, for `request.environment.get`.
    pub environment: &'a BTreeMap<String, Value>,
    pub spec: Option<&'a Spec>,
    pub spec_strict: bool,
}

/// What a request leaves behind for the later requests of the run, across files. The app keeps
/// one per window and passes it to [`super::Runner::execute_in`], so globals, cookies and tokens
/// outlive a single Send as in the IDE.
#[derive(Default)]
pub struct Session {
    pub(super) globals: BTreeMap<String, Value>,
    pub(super) global_headers: Vec<(String, String)>,
    pub(super) jar: CookieJar,
    /// OAuth tokens fetched in this session, reused while valid.
    pub(super) tokens: TokenCache,
    /// Set with `--bail` once a request did not pass; no further request starts.
    pub(super) bailed: bool,
}

impl Session {
    /// `client.global` values set so far, for the app's variable explanation.
    #[must_use]
    pub fn globals(&self) -> &BTreeMap<String, Value> {
        &self.globals
    }

    /// Forgets every `client.global` value; global headers, cookies and tokens stay.
    pub fn clear_globals(&mut self) {
        self.globals.clear();
    }
}

/// Effective environment values: private wins over public, as in variable lookup.
pub(super) fn environment_values(env: &EnvSet) -> BTreeMap<String, Value> {
    env.public
        .iter()
        .chain(&env.private)
        .map(|(name, variable)| (name.clone(), variable.value.clone()))
        .collect()
}

/// Runs the pre-request handlers, resolves, sends and checks one request; what it leaves
/// behind goes into `session`.
pub(super) async fn run_request<E: Engine>(
    engine: &E,
    file: &FileContext<'_>,
    request: &Request,
    ctx: &ResolveContext,
    session: &mut Session,
    events: EventSink<'_>,
) -> RequestResult {
    let before = session.globals.clone();
    let result = run_steps(engine, file, request, ctx, session, events).await;
    // A handler can print a private value the request does not use, which the request's own
    // masker does not know; logs get every private value masked, whatever step ended the request.
    let secrets = if file.show_secrets {
        Masker::default()
    } else {
        pre_request::secret_masker(ctx)
    };
    RequestResult {
        globals_set: changed(&before, &session.globals),
        logs: masked_logs(result.logs, &secrets),
        ..result
    }
}

async fn run_steps<E: Engine>(
    engine: &E,
    file: &FileContext<'_>,
    request: &Request,
    ctx: &ResolveContext,
    session: &mut Session,
    events: EventSink<'_>,
) -> RequestResult {
    let mut result = empty_result(file, request);
    if let Some(diagnostic) = parse_error(file.parsed, request) {
        result.error = Some(diagnostic_error(diagnostic));
        return result;
    }
    let mut pre_logs = Vec::new();
    let mut shared = Shared {
        globals: &mut session.globals,
        global_headers: &mut session.global_headers,
        environment: file.environment,
        logs: &mut pre_logs,
    };
    let applied = pre_request::apply(file.parsed, request, ctx, file.workspace_root, &mut shared);
    result.logs = script_logs(ScriptPhase::PreRequest, pre_logs);
    let mut ctx = match applied {
        Ok(ctx) => ctx,
        Err(error) => {
            result.error = Some(error);
            return if file.show_secrets {
                result
            } else {
                masked(result, &pre_request::secret_masker(ctx))
            };
        }
    };
    // An error message can quote a value a handler copied from a secret source.
    let failed = |mut result: RequestResult, error: ResultError, ctx: &ResolveContext| {
        result.error = Some(error);
        if file.show_secrets {
            result
        } else {
            masked(result, &pre_request::secret_masker(ctx))
        }
    };
    if let Err(diagnostics) = session
        .tokens
        .prepare(engine, file.parsed, request, &mut ctx)
        .await
    {
        return failed(result, first_error(&diagnostics), &ctx);
    }
    let prepared = match prepare(file, request, &ctx) {
        Ok(prepared) => prepared,
        Err(error) => return failed(result, error, &ctx),
    };
    let masker = if file.show_secrets {
        Masker::default()
    } else {
        let copied = pre_request::secret_values(&ctx);
        Masker::new(
            prepared
                .resolved
                .secrets
                .iter()
                .chain(&prepared.redirect_secrets)
                .chain(&copied),
        )
    };
    let result = send(engine, result, &prepared, file, session, &masker, events).await;
    masked(result, &masker)
}

fn script_logs(handler: ScriptPhase, lines: Vec<String>) -> Vec<ScriptLog> {
    lines
        .into_iter()
        .map(|message| ScriptLog { handler, message })
        .collect()
}

fn masked_logs(logs: Vec<ScriptLog>, masker: &Masker) -> Vec<ScriptLog> {
    logs.into_iter()
        .map(|log| ScriptLog {
            message: masker.apply(&log.message),
            ..log
        })
        .collect()
}

/// What [`prepare`] checked before anything is sent.
struct Prepared {
    resolved: Resolved,
    /// What the pre-request handlers set, for `request.variables.get` in response handlers.
    variables: BTreeMap<String, Value>,
    sources: Vec<Source>,
    redirect: Option<Target>,
    redirect_secrets: Vec<String>,
}

/// Sends the resolved request, runs its handlers and writes a response redirect.
// One more parameter than clippy likes; bundling them would only rename `send`'s inputs.
#[allow(clippy::too_many_arguments)]
async fn send<E: Engine>(
    engine: &E,
    mut result: RequestResult,
    prepared: &Prepared,
    file: &FileContext<'_>,
    session: &mut Session,
    masker: &Masker,
    events: EventSink<'_>,
) -> RequestResult {
    result.warnings = prepared.resolved.warnings.iter().map(warning).collect();
    let sent = with_global_headers(&prepared.resolved.request, &session.global_headers);
    result.request = Some(RequestInfo {
        method: sent.method.clone(),
        url: sent.url.clone(),
    });
    let id = result.id.clone();
    let mut on_phase = |phase| {
        events(RunEvent::RequestPhase {
            id: id.clone(),
            phase,
        });
    };
    let sent_result = engine
        .send_observed(&sent, &mut session.jar, &mut on_phase)
        .await;
    let response = match sent_result {
        Ok(response) => response,
        Err(error) => {
            result.exchange = capture(file.capture, &sent, None, masker);
            result.error = Some(ResultError {
                phase: error.phase,
                ..ResultError::new(error.kind.code(), error.message)
            });
            return result;
        }
    };
    result.exchange = capture(file.capture, &sent, Some(&response), masker);
    events(RunEvent::ResponseReceived {
        id: result.id.clone(),
        response: Box::new(received(&response, masker)),
    });
    result.response = Some(ResponseInfo {
        status: response.status,
        duration: response.timings.total,
        size_bytes: response.body.len(),
    });
    let run = HandlerRun {
        sent: &sent,
        response: &response,
        environment: file.environment,
        variables: &prepared.variables,
    };
    let outcome = run_handlers(
        &run,
        &prepared.sources,
        session.globals.clone(),
        session.global_headers.clone(),
    );
    session.globals = outcome.globals;
    session.global_headers = outcome.global_headers;
    result.checks = outcome.checks;
    result.globals_set = outcome.globals_set;
    result
        .logs
        .extend(script_logs(ScriptPhase::Response, outcome.logs));
    if let Some(spec) = file.spec {
        let check = schema::check(spec, &sent, &response, masker);
        result
            .checks
            .extend(schema::strict_failure(&check, file.spec_strict));
        result.schema = Some(check);
    }
    let written = prepared
        .redirect
        .as_ref()
        .map(|target| redirect::write(target, &response.body));
    result.error = outcome.error.or_else(|| written.and_then(Result::err));
    result
}

/// Adds the `client.global.headers` the request does not set itself (any case), after its own.
#[must_use]
pub fn with_global_headers(
    request: &ResolvedRequest,
    global: &[(String, String)],
) -> ResolvedRequest {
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
        schema: result.schema.map(|check| schema::masked(check, masker)),
        logs: masked_logs(result.logs, masker),
        ..result
    }
}

/// Everything that can fail before the request is sent, once tokens are acquired.
fn prepare(
    file: &FileContext<'_>,
    request: &Request,
    ctx: &ResolveContext,
) -> Result<Prepared, ResultError> {
    let resolved = resolve(file.parsed, request, ctx).map_err(|d| first_error(&d))?;
    let sources = load_sources(
        file.parsed,
        &request.response_handlers,
        &ctx.trust,
        file.workspace_root,
    )?;
    let (redirect, redirect_secrets) = match redirect::plan(file.parsed, request, ctx)? {
        Some((target, secrets)) => (Some(target), secrets),
        None => (None, Vec::new()),
    };
    Ok(Prepared {
        resolved,
        variables: ctx.request_variables.clone(),
        sources,
        redirect,
        redirect_secrets,
    })
}

/// A parse error that belongs to no request, e.g. a block without a request line.
pub(super) fn orphan_result(file: &FileContext<'_>, diagnostic: &Diagnostic) -> RequestResult {
    let line = diagnostic.span.start.line;
    RequestResult {
        id: orphan_id(file.display, line),
        file: PathBuf::from(file.display),
        line,
        name: None,
        request: None,
        response: None,
        checks: Vec::new(),
        globals_set: Vec::new(),
        warnings: Vec::new(),
        error: Some(diagnostic_error(diagnostic)),
        exchange: None,
        schema: None,
        logs: Vec::new(),
    }
}

fn empty_result(file: &FileContext<'_>, request: &Request) -> RequestResult {
    let planned = planned_request(file.display, request);
    RequestResult {
        id: planned.id,
        file: PathBuf::from(file.display),
        line: planned.line,
        name: planned.name,
        request: None,
        response: None,
        checks: Vec::new(),
        globals_set: Vec::new(),
        warnings: Vec::new(),
        error: None,
        exchange: None,
        schema: None,
        logs: Vec::new(),
    }
}

/// How a request appears in `runStarted` and `requestStarted`, with the id of its result.
pub(super) fn planned_request(display: &str, request: &Request) -> PlannedRequest {
    PlannedRequest {
        id: format!("{display}#{}", request.key.trim_start_matches('#')),
        file: display.to_owned(),
        line: request.url.span.start.line,
        name: request
            .name
            .as_ref()
            .or(request.title.as_ref())
            .map(|n| n.value.clone()),
        method: Some(request.method.value.to_ascii_uppercase()),
    }
}

pub(super) fn planned_orphan(display: &str, diagnostic: &Diagnostic) -> PlannedRequest {
    let line = diagnostic.span.start.line;
    PlannedRequest {
        id: orphan_id(display, line),
        file: display.to_owned(),
        line,
        name: None,
        method: None,
    }
}

fn orphan_id(display: &str, line: usize) -> String {
    format!("{display}#line:{line}")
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
                location: None,
                phase: None,
                script_location: None,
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
        location: Some(diagnostic.span),
        phase: None,
        script_location: None,
    }
}

fn warning(diagnostic: &Diagnostic) -> ResultWarning {
    ResultWarning {
        kind: diagnostic.kind.code().to_owned(),
        message: diagnostic.message.clone(),
        line: diagnostic.span.start.line,
    }
}
