//! Runs `.http` files in order and collects a [`RunSummary`].
//!
//! Requests run sequentially in file order and files in the order given, so
//! `client.global` values, `client.global.headers` and the cookie jar carry
//! over across files of one run, as in `ijhttp`. Usage errors that
//! stop the whole run (unknown environment, unreadable file) are returned as
//! [`RunError`]; everything that concerns one request ends up in its result.

mod cancel;
mod capture;
mod error;
mod events;
mod execute;
mod explain;
mod files;
mod handlers;
mod pre_request;
mod preflight;
mod production;
mod redirect;
mod schema;
mod select;
mod trust;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Engine;
use crate::env::{EnvFiles, EnvSet, load_env};
use crate::exchange::RequestOptions;
use crate::report::{Outcome, RequestResult, RunSummary};
use crate::resolve::{AllowEnv, ResolveContext, Trust};
use crate::spec::Spec;
use crate::syntax::{ParsedFile, Request, RequestStatus, parse_file};

pub use cancel::CancelToken;
pub use capture::{Capture, LOG_BODY_LIMIT};
pub use error::{RunError, writing_summary};
pub use events::{EventSink, PlannedRequest, ReceivedResponse, RunEvent};
pub use execute::{Session as RunSession, with_global_headers};
pub use explain::{
    OverviewEntry, RequestTarget, explain_variable, list_variables, request_targets,
    reveal_variable, variable_overview,
};
pub use files::{collect_http_files, trust_root};
pub use production::{DEFAULT_PRODUCTION_PATTERN, ProductionPattern, is_writing};
pub use select::{SelectError, Selector, select};
pub use trust::{TrustNeeds, trust_needs};

/// Everything a run needs besides the files.
// Independent switches of the CLI and the app; an enum per flag would only rename them.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct RunOptions {
    /// Base for displayed paths, ids and `run.workspace`; trust uses [`trust_root`] per file.
    pub workspace_root: PathBuf,
    pub environment: Option<String>,
    pub public_env_file: Option<PathBuf>,
    pub private_env_file: Option<PathBuf>,
    pub cli_variables: BTreeMap<String, String>,
    pub cli_private_variables: BTreeMap<String, String>,
    /// Values given for this run only (the app's missing-variable prompt): they win over every
    /// other source, are masked like private values and are never stored.
    pub once_values: BTreeMap<String, String>,
    pub allow_env: AllowEnv,
    pub allow_outside_workspace: bool,
    /// Keep private values in results instead of masking them ([`crate::resolve::Masker`]).
    pub show_secrets: bool,
    /// Checked before each request; once cancelled, no further request starts.
    pub cancel: CancelToken,
    /// How much of each exchange the results keep for a log.
    pub capture: Capture,
    /// Stop after the first request that does not pass (`--bail`).
    pub bail: bool,
    /// Compare each response with this spec (`--spec`); the result is [`RequestResult::schema`].
    pub spec: Option<Arc<Spec>>,
    /// Deviations and undocumented status codes fail the request (`--spec-strict`).
    pub spec_strict: bool,
    /// Network settings every request starts from (`--connect-timeout`, `--socket-timeout`,
    /// `--max-redirects`, `--proxy`, `--no-proxy`); the request's directives win.
    pub request_defaults: RequestOptions,
}

impl RunOptions {
    #[must_use]
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            workspace_root,
            environment: None,
            public_env_file: None,
            private_env_file: None,
            cli_variables: BTreeMap::new(),
            cli_private_variables: BTreeMap::new(),
            once_values: BTreeMap::new(),
            allow_env: AllowEnv::None,
            allow_outside_workspace: false,
            show_secrets: false,
            cancel: CancelToken::default(),
            capture: Capture::None,
            bail: false,
            spec: None,
            spec_strict: false,
            request_defaults: RequestOptions::default(),
        }
    }

    /// The resolve context for `path`. Trust checks and env lookup use the file's own trust
    /// root, not the display workspace, so each path argument is judged on its own.
    ///
    /// # Errors
    ///
    /// An env file problem or an unknown environment.
    pub fn context(&self, path: &Path) -> Result<ResolveContext, RunError> {
        let root = trust_root(path);
        let dir = path.parent().unwrap_or(&root);
        let env_files = EnvFiles::locate(
            dir,
            &root,
            self.public_env_file.clone(),
            self.private_env_file.clone(),
        );
        let env: EnvSet =
            load_env(&env_files, self.environment.as_deref()).map_err(RunError::Env)?;
        let mut ctx = ResolveContext::new(root.clone());
        ctx.env = env;
        ctx.cli_variables.clone_from(&self.cli_variables);
        ctx.cli_private_variables
            .clone_from(&self.cli_private_variables);
        ctx.once_values.clone_from(&self.once_values);
        ctx.request_defaults.clone_from(&self.request_defaults);
        ctx.trust = Trust {
            workspace_root: root,
            allow_env: self.allow_env.clone(),
            allow_outside_workspace: self.allow_outside_workspace,
        };
        Ok(ctx)
    }
}

/// Runs the pre-request handlers of `request` with no globals from earlier requests and returns
/// the context to resolve it with and the `client.global.headers` they set (add them to the
/// resolved request with [`with_global_headers`]), for a single send outside a run (`relay send`).
///
/// # Errors
///
/// A blocked or missing handler file, or a failing handler; the message masks secret values.
pub fn apply_pre_request(
    parsed: &ParsedFile,
    request: &Request,
    ctx: &ResolveContext,
    workspace_root: &Path,
) -> Result<(ResolveContext, Vec<(String, String)>), crate::report::ResultError> {
    let mut globals = BTreeMap::new();
    let mut global_headers = Vec::new();
    let environment = execute::environment_values(&ctx.env);
    let mut shared = pre_request::Shared {
        globals: &mut globals,
        global_headers: &mut global_headers,
        environment: &environment,
        // `relay send` shows the request and the response only.
        logs: &mut Vec::new(),
    };
    let ctx =
        pre_request::apply(parsed, request, ctx, workspace_root, &mut shared).map_err(|error| {
            let masker = pre_request::secret_masker(ctx);
            crate::report::ResultError {
                message: masker.apply(&error.message),
                ..error
            }
        })?;
    Ok((ctx, global_headers))
}

/// Files read, parsed and given their context; nothing has been sent yet.
pub struct Plan {
    files: Vec<PreparedFile>,
}

impl Plan {
    /// Keeps only the requests whose result ids are in `ids`, in plan order.
    ///
    /// # Errors
    ///
    /// [`RunError::UnknownRequests`] naming the ids the plan does not contain.
    pub fn restrict(self, ids: &[String]) -> Result<Self, RunError> {
        let planned: BTreeSet<String> = self
            .files
            .iter()
            .flat_map(PreparedFile::planned)
            .map(|request| request.id)
            .collect();
        let unknown: Vec<String> = ids
            .iter()
            .filter(|id| !planned.contains(*id))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            return Err(RunError::UnknownRequests { ids: unknown });
        }
        let keep: BTreeSet<String> = ids.iter().cloned().collect();
        let files = self
            .files
            .into_iter()
            .map(|file| PreparedFile {
                keep: Some(keep.clone()),
                ..file
            })
            .collect();
        Ok(Self { files })
    }

    /// Methods of the requests that write ([`is_writing`]), uppercased, in run order.
    /// Requests that cannot be sent because of syntax errors are left out.
    #[must_use]
    pub fn writing_methods(&self) -> Vec<String> {
        self.files
            .iter()
            .flat_map(PreparedFile::steps)
            .filter_map(|step| match step {
                Step::Request(request) if request.status == RequestStatus::Ready => Some(request),
                _ => None,
            })
            .map(|request| request.method.value.to_ascii_uppercase())
            .filter(|method| is_writing(method))
            .collect()
    }
}

struct PreparedFile {
    parsed: ParsedFile,
    ctx: ResolveContext,
    display: String,
    /// Index into `parsed.requests` when only that request runs.
    only: Option<usize>,
    /// Result ids that run when the plan was restricted ([`Plan::restrict`]).
    keep: Option<BTreeSet<String>>,
}

impl PreparedFile {
    /// What this file yields in the run with its planned entry: one selected request, or every
    /// step in line order, less the ones a restriction leaves out.
    fn entries(&self) -> Vec<(Step<'_>, PlannedRequest)> {
        let all = match self.only {
            Some(index) => vec![Step::Request(&self.parsed.requests[index])],
            None => steps(&self.parsed),
        };
        all.into_iter()
            .map(|step| {
                let planned = match step {
                    Step::Request(request) => execute::planned_request(&self.display, request),
                    Step::Orphan(diagnostic) => execute::planned_orphan(&self.display, diagnostic),
                };
                (step, planned)
            })
            .filter(|(_, planned)| {
                self.keep
                    .as_ref()
                    .is_none_or(|ids| ids.contains(&planned.id))
            })
            .collect()
    }

    fn steps(&self) -> Vec<Step<'_>> {
        self.entries().into_iter().map(|(step, _)| step).collect()
    }

    fn planned(&self) -> Vec<PlannedRequest> {
        self.entries()
            .into_iter()
            .map(|(_, planned)| planned)
            .collect()
    }
}

/// What a file yields, in line order: requests and parse errors outside any request.
enum Step<'a> {
    Request(&'a Request),
    Orphan(&'a Diagnostic),
}

impl Step<'_> {
    fn line(&self) -> usize {
        match self {
            Self::Request(request) => request.span.start.line,
            Self::Orphan(diagnostic) => diagnostic.span.start.line,
        }
    }
}

fn steps(parsed: &ParsedFile) -> Vec<Step<'_>> {
    let inside_request = |diagnostic: &Diagnostic| {
        parsed
            .requests
            .iter()
            .any(|request| request.span.range().contains(&diagnostic.span.start.offset))
    };
    let orphans = parsed
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && !inside_request(d))
        .map(Step::Orphan);
    let mut steps: Vec<_> = parsed
        .requests
        .iter()
        .map(Step::Request)
        .chain(orphans)
        .collect();
    steps.sort_by_key(Step::line);
    steps
}

pub struct Runner<E> {
    engine: E,
    options: RunOptions,
}

impl<E: Engine> Runner<E> {
    pub fn new(engine: E, options: RunOptions) -> Self {
        Self { engine, options }
    }

    /// [`Self::plan`] followed by [`Self::execute`].
    pub async fn run(&self, files: &[PathBuf]) -> Result<RunSummary, RunError> {
        let plan = self.plan(files)?;
        Ok(self.execute(plan).await)
    }

    /// Plans the one request `selector` names in `path`, for the app's Send. It runs with its
    /// handlers and checks in a fresh session, like a run of a file with only this request.
    ///
    /// # Errors
    ///
    /// An unreadable file, an env problem, or a selector that names no single request.
    pub fn plan_request(&self, path: &Path, selector: &Selector) -> Result<Plan, RunError> {
        Self::select_one(self.prepare(path)?, path, selector)
    }

    /// [`Self::plan_request`] for `text` as the content of `path`, e.g. an unsaved editor buffer.
    ///
    /// # Errors
    ///
    /// An env problem, or a selector that names no single request.
    pub fn plan_request_text(
        &self,
        path: &Path,
        text: &str,
        selector: &Selector,
    ) -> Result<Plan, RunError> {
        let file = self.prepare_parsed(path, parse_file(path, text))?;
        Self::select_one(file, path, selector)
    }

    fn select_one(
        mut file: PreparedFile,
        path: &Path,
        selector: &Selector,
    ) -> Result<Plan, RunError> {
        let index = select(&file.parsed, selector)
            .map(|request| request.position - 1)
            .map_err(|error| RunError::Select {
                path: path.to_path_buf(),
                error,
            })?;
        file.only = Some(index);
        Ok(Plan { files: vec![file] })
    }

    /// Reads, parses and builds every file's context, so a usage error ends
    /// the run before any request is sent.
    ///
    /// # Errors
    ///
    /// The first unreadable file or env problem.
    pub fn plan(&self, files: &[PathBuf]) -> Result<Plan, RunError> {
        let files = files
            .iter()
            .map(|path| self.prepare(path))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Plan { files })
    }

    /// Sends the planned requests in order.
    pub async fn execute(&self, plan: Plan) -> RunSummary {
        self.execute_with(plan, &mut |_| {}).await
    }

    /// [`Self::execute`], reporting each step to `events` as it happens.
    pub async fn execute_with(&self, plan: Plan, events: EventSink<'_>) -> RunSummary {
        self.execute_in(plan, &mut RunSession::default(), events)
            .await
    }

    /// [`Self::execute_with`] in a session that started before this run: globals, cookies and
    /// tokens it holds are used, and what the run sets stays in it.
    pub async fn execute_in(
        &self,
        plan: Plan,
        session: &mut RunSession,
        events: EventSink<'_>,
    ) -> RunSummary {
        let started_at = SystemTime::now();
        let clock = Instant::now();
        events(RunEvent::RunStarted {
            requests: plan.files.iter().flat_map(PreparedFile::planned).collect(),
        });
        session.bailed = false;
        let mut results = Vec::new();
        let mut not_run = 0;
        for file in &plan.files {
            not_run += self.run_file(file, session, &mut results, events).await;
        }
        let summary = RunSummary {
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at,
            duration: clock.elapsed(),
            environment: self.options.environment.clone(),
            workspace: self.options.workspace_root.clone(),
            results,
            cancelled: self.options.cancel.is_cancelled(),
            not_run,
        };
        events(RunEvent::RunFinished {
            summary: Box::new(summary.clone()),
        });
        summary
    }

    fn prepare(&self, path: &Path) -> Result<PreparedFile, RunError> {
        self.prepare_parsed(path, files::read_and_parse(path)?)
    }

    fn prepare_parsed(&self, path: &Path, parsed: ParsedFile) -> Result<PreparedFile, RunError> {
        Ok(PreparedFile {
            parsed,
            ctx: self.options.context(path)?,
            display: files::relative(path, &self.options.workspace_root),
            only: None,
            keep: None,
        })
    }

    /// Appends the file's results; returns how many requests were skipped because the run
    /// was cancelled.
    async fn run_file(
        &self,
        prepared: &PreparedFile,
        session: &mut execute::Session,
        results: &mut Vec<RequestResult>,
        events: EventSink<'_>,
    ) -> usize {
        let environment = execute::environment_values(&prepared.ctx.env);
        let file = execute::FileContext {
            parsed: &prepared.parsed,
            workspace_root: &self.options.workspace_root,
            display: &prepared.display,
            show_secrets: self.options.show_secrets,
            capture: self.options.capture,
            environment: &environment,
            spec: self.options.spec.as_deref(),
            spec_strict: self.options.spec_strict,
        };
        let mut ctx = prepared.ctx.clone();
        let mut skipped = 0;
        for (step, planned) in prepared.entries() {
            if self.options.cancel.is_cancelled() || session.bailed {
                skipped += usize::from(matches!(step, Step::Request(_)));
                continue;
            }
            events(RunEvent::RequestStarted { request: planned });
            let result = match step {
                Step::Orphan(diagnostic) => execute::orphan_result(&file, diagnostic),
                Step::Request(request) => {
                    ctx.globals.clone_from(&session.globals);
                    let result =
                        execute::run_request(&self.engine, &file, request, &ctx, session, events)
                            .await;
                    session.bailed = self.options.bail && result.outcome() != Outcome::Passed;
                    result
                }
            };
            events::emit_finished(events, result.clone());
            results.push(result);
        }
        skipped
    }
}
