//! Runs `.http` files in order and collects a [`RunSummary`].
//!
//! Requests run sequentially in file order and files in the order given, so
//! `client.global` chains work across files, as in `ijhttp`. Usage errors that
//! stop the whole run (unknown environment, unreadable file) are returned as
//! [`RunError`]; everything that concerns one request ends up in its result.

mod execute;
mod files;
mod handlers;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use serde_json::Value;

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Engine;
use crate::env::{EnvError, EnvFiles, EnvSet, load_env};
use crate::report::{RequestResult, RunSummary};
use crate::resolve::{AllowEnv, ResolveContext, Trust};
use crate::syntax::{ParsedFile, Request};

pub use files::{collect_http_files, trust_root};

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
        }
    }
}

impl std::error::Error for RunError {}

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

    /// Reads, parses and builds every file's context first, so a usage error
    /// ends the run before any request is sent.
    pub async fn run(&self, files: &[PathBuf]) -> Result<RunSummary, RunError> {
        let started_at = SystemTime::now();
        let clock = Instant::now();
        let prepared = files
            .iter()
            .map(|path| self.prepare(path))
            .collect::<Result<Vec<_>, _>>()?;
        let mut globals = BTreeMap::new();
        let mut results = Vec::new();
        for file in &prepared {
            results.extend(self.run_file(file, &mut globals).await);
        }
        Ok(RunSummary {
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at,
            duration: clock.elapsed(),
            environment: self.options.environment.clone(),
            workspace: self.options.workspace_root.clone(),
            results,
        })
    }

    fn prepare(&self, path: &Path) -> Result<PreparedFile, RunError> {
        Ok(PreparedFile {
            parsed: files::read_and_parse(path)?,
            ctx: self.context(path)?,
            display: files::relative(path, &self.options.workspace_root),
        })
    }

    async fn run_file(
        &self,
        prepared: &PreparedFile,
        globals: &mut BTreeMap<String, Value>,
    ) -> Vec<RequestResult> {
        let file = execute::FileContext {
            parsed: &prepared.parsed,
            display: &prepared.display,
        };
        let mut ctx = prepared.ctx.clone();
        let mut results = Vec::new();
        for step in steps(&prepared.parsed) {
            let request = match step {
                Step::Orphan(diagnostic) => {
                    results.push(execute::orphan_result(&file, diagnostic));
                    continue;
                }
                Step::Request(request) => request,
            };
            ctx.globals.clone_from(globals);
            let (result, next_globals) =
                execute::run_request(&self.engine, &file, request, &ctx).await;
            *globals = next_globals;
            results.push(result);
        }
        results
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
