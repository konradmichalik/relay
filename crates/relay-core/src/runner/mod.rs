//! Runs `.http` files in order and collects a [`RunSummary`].
//!
//! Requests run sequentially in file order and files in the order given, so
//! `client.global` values, `client.global.headers` and the cookie jar carry
//! over across files of one run, as in `ijhttp`. Usage errors that
//! stop the whole run (unknown environment, unreadable file) are returned as
//! [`RunError`]; everything that concerns one request ends up in its result.

mod cancel;
mod capture;
mod execute;
mod files;
mod handlers;
mod production;
mod redirect;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Engine;
use crate::env::{EnvError, EnvFiles, EnvSet, load_env};
use crate::report::{Outcome, RequestResult, RunSummary};
use crate::resolve::{AllowEnv, ResolveContext, Trust};
use crate::syntax::{ParsedFile, Request, RequestStatus};

pub use cancel::CancelToken;
pub use capture::{Capture, LOG_BODY_LIMIT};
pub use files::{collect_http_files, trust_root};
pub use production::{DEFAULT_PRODUCTION_PATTERN, ProductionPattern, WRITING_METHODS, is_writing};

/// Everything a run needs besides the files.
#[derive(Debug, Clone)]
pub struct RunOptions {
    /// Base for displayed paths, ids and `run.workspace`; trust uses [`trust_root`] per file.
    pub workspace_root: PathBuf,
    pub environment: Option<String>,
    pub public_env_file: Option<PathBuf>,
    pub private_env_file: Option<PathBuf>,
    pub cli_variables: BTreeMap<String, String>,
    pub cli_private_variables: BTreeMap<String, String>,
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
            allow_env: AllowEnv::None,
            allow_outside_workspace: false,
            show_secrets: false,
            cancel: CancelToken::default(),
            capture: Capture::None,
            bail: false,
        }
    }
}

/// A problem that ends the run before or between requests.
#[derive(Debug)]
pub enum RunError {
    Env(EnvError),
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The TLS stack or the async runtime could not be set up.
    Setup(String),
    /// The given paths contain no request at all.
    NoRequests {
        paths: Vec<PathBuf>,
    },
    /// Writing requests against a production environment were not confirmed.
    ProductionConfirmationRequired {
        environment: String,
        /// Writing methods in run order, repeated per request.
        methods: Vec<String>,
        /// The user was asked and declined, as opposed to no way to ask.
        declined: bool,
    },
}

impl RunError {
    /// Stable code; the prefix decides the exit code.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Env(error) => error.kind().code(),
            Self::Read { .. } => "usage.unreadable_file",
            Self::Setup(_) => "transport.setup",
            Self::NoRequests { .. } => "usage.no_requests",
            Self::ProductionConfirmationRequired { .. } => "usage.production_confirmation_required",
        }
    }
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Env(error) => write!(f, "{error}"),
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::Setup(message) => write!(f, "setup failed: {message}"),
            Self::NoRequests { paths } => {
                let paths: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
                write!(f, "no requests found in {}", paths.join(", "))
            }
            Self::ProductionConfirmationRequired {
                environment,
                methods,
                declined,
            } => {
                let what = writing_summary(methods);
                if *declined {
                    write!(
                        f,
                        "not confirmed; {what} to production environment \"{environment}\" were not sent"
                    )
                } else {
                    write!(
                        f,
                        "{what} to production environment \"{environment}\" need confirmation; pass --yes to send them"
                    )
                }
            }
        }
    }
}

impl std::error::Error for RunError {}

/// `2 writing requests (POST, DELETE)`: the count and each method once, in run order.
#[must_use]
pub fn writing_summary(methods: &[String]) -> String {
    let mut distinct: Vec<&str> = Vec::new();
    for method in methods {
        if !distinct.contains(&method.as_str()) {
            distinct.push(method);
        }
    }
    let noun = if methods.len() == 1 {
        "writing request"
    } else {
        "writing requests"
    };
    format!("{} {noun} ({})", methods.len(), distinct.join(", "))
}

/// Files read, parsed and given their context; nothing has been sent yet.
pub struct Plan {
    files: Vec<PreparedFile>,
}

impl Plan {
    /// Methods of the requests that write ([`is_writing`]), uppercased, in run order.
    /// Requests that cannot be sent because of syntax errors are left out.
    #[must_use]
    pub fn writing_methods(&self) -> Vec<String> {
        self.files
            .iter()
            .flat_map(|file| &file.parsed.requests)
            .filter(|request| request.status == RequestStatus::Ready)
            .map(|request| request.method.value.to_ascii_uppercase())
            .filter(|method| is_writing(method))
            .collect()
    }
}

struct PreparedFile {
    parsed: ParsedFile,
    ctx: ResolveContext,
    display: String,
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
        let started_at = SystemTime::now();
        let clock = Instant::now();
        let mut session = execute::Session::default();
        let mut results = Vec::new();
        let mut not_run = 0;
        for file in &plan.files {
            not_run += self.run_file(file, &mut session, &mut results).await;
        }
        RunSummary {
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at,
            duration: clock.elapsed(),
            environment: self.options.environment.clone(),
            workspace: self.options.workspace_root.clone(),
            results,
            cancelled: self.options.cancel.is_cancelled(),
            not_run,
        }
    }

    fn prepare(&self, path: &Path) -> Result<PreparedFile, RunError> {
        Ok(PreparedFile {
            parsed: files::read_and_parse(path)?,
            ctx: self.context(path)?,
            display: files::relative(path, &self.options.workspace_root),
        })
    }

    /// Appends the file's results; returns how many requests were skipped because the run
    /// was cancelled.
    async fn run_file(
        &self,
        prepared: &PreparedFile,
        session: &mut execute::Session,
        results: &mut Vec<RequestResult>,
    ) -> usize {
        let environment = execute::environment_values(&prepared.ctx.env);
        let file = execute::FileContext {
            parsed: &prepared.parsed,
            display: &prepared.display,
            show_secrets: self.options.show_secrets,
            capture: self.options.capture,
            environment: &environment,
        };
        let mut ctx = prepared.ctx.clone();
        let mut skipped = 0;
        for step in steps(&prepared.parsed) {
            if self.options.cancel.is_cancelled() || session.bailed {
                skipped += usize::from(matches!(step, Step::Request(_)));
                continue;
            }
            let request = match step {
                Step::Orphan(diagnostic) => {
                    results.push(execute::orphan_result(&file, diagnostic));
                    continue;
                }
                Step::Request(request) => request,
            };
            ctx.globals.clone_from(&session.globals);
            let result = execute::run_request(&self.engine, &file, request, &ctx, session).await;
            session.bailed = self.options.bail && result.outcome() != Outcome::Passed;
            results.push(result);
        }
        skipped
    }

    /// Trust checks and env lookup use the file's own trust root, not the
    /// display workspace, so each path argument is judged on its own.
    fn context(&self, path: &Path) -> Result<ResolveContext, RunError> {
        let options = &self.options;
        let root = trust_root(path);
        let dir = path.parent().unwrap_or(&root);
        let env_files = EnvFiles::locate(
            dir,
            &root,
            options.public_env_file.clone(),
            options.private_env_file.clone(),
        );
        let env: EnvSet =
            load_env(&env_files, options.environment.as_deref()).map_err(RunError::Env)?;
        let mut ctx = ResolveContext::new(root.clone());
        ctx.env = env;
        ctx.cli_variables.clone_from(&options.cli_variables);
        ctx.cli_private_variables
            .clone_from(&options.cli_private_variables);
        ctx.trust = Trust {
            workspace_root: root,
            allow_env: options.allow_env.clone(),
            allow_outside_workspace: options.allow_outside_workspace,
        };
        Ok(ctx)
    }
}
