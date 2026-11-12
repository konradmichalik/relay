//! `send`, `check`, `import`, `open`, `spec` and `completions`, plus what they share: env and trust flags, diagnostics output.

pub mod check;
pub mod completions;
pub mod import;
pub mod open;
pub mod send;
pub mod spec;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use clap::Args;
use relay_core::Diagnostic;
use relay_core::Severity;
use relay_core::dialect::{Dialect, analyze};
use relay_core::env::{EnvError, EnvFiles, load_env};
use relay_core::resolve::{AllowEnv, ResolveContext, Trust};
use relay_core::runner::trust_root;
use relay_core::syntax::ParsedFile;

use crate::EXIT_USAGE;

/// Env and trust flags with the same names and rules as `relay run`.
#[derive(Args)]
pub struct EnvArgs {
    /// Environment name from the env files.
    #[arg(short = 'e', long = "env")]
    env: Option<String>,
    /// Public env file instead of the lookup next to the `.http` file.
    #[arg(long)]
    env_file: Option<PathBuf>,
    /// Private env file instead of the lookup next to the `.http` file.
    #[arg(long)]
    private_env_file: Option<PathBuf>,
    /// Variable as `name=value`, repeatable.
    #[arg(short = 'V', value_parser = parse_variable)]
    variables: Vec<(String, String)>,
    /// Private variable as `name=value`, repeatable.
    #[arg(short = 'P', value_parser = parse_variable)]
    private_variables: Vec<(String, String)>,
    /// Allow `{{$env.NAME}}`: all variables, or a comma-separated list of names.
    #[arg(long, num_args = 0..=1, default_missing_value = "*", value_name = "NAMES")]
    allow_env: Option<String>,
    /// Allow body and handler files outside the workspace.
    #[arg(long)]
    allow_outside_workspace: bool,
}

impl EnvArgs {
    /// The resolve context of one `.http` file, built like the runner does:
    /// trust root per file, env lookup from the file's folder up to that root.
    pub fn context(&self, file: &Path) -> Result<ResolveContext, EnvError> {
        let root = trust_root(file);
        let dir = file.parent().unwrap_or(&root);
        let env_files = EnvFiles::locate(
            dir,
            &root,
            self.env_file.clone(),
            self.private_env_file.clone(),
        );
        let mut ctx = ResolveContext::new(root.clone());
        ctx.env = load_env(&env_files, self.env.as_deref())?;
        ctx.cli_variables = to_map(&self.variables);
        ctx.cli_private_variables = to_map(&self.private_variables);
        ctx.trust = Trust {
            workspace_root: root,
            allow_env: allow_env(self.allow_env.as_deref()),
            allow_outside_workspace: self.allow_outside_workspace,
        };
        Ok(ctx)
    }
}

fn to_map(pairs: &[(String, String)]) -> BTreeMap<String, String> {
    pairs.iter().cloned().collect()
}

fn parse_variable(raw: &str) -> Result<(String, String), String> {
    raw.split_once('=')
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| format!("expected name=value, got `{raw}`"))
}

fn allow_env(raw: Option<&str>) -> AllowEnv {
    match raw {
        None => AllowEnv::None,
        Some("*") => AllowEnv::All,
        Some(names) => AllowEnv::Names(
            names
                .split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .collect::<BTreeSet<_>>(),
        ),
    }
}

/// `docs/implementation.md` §9: the kind prefix decides the exit code.
pub fn exit_code_for_kind(kind: &str) -> u8 {
    if kind.starts_with("usage.") {
        EXIT_USAGE
    } else if kind.starts_with("transport.") {
        2
    } else if kind.starts_with("script.") {
        1
    } else {
        3
    }
}

/// One diagnostic as `file:line severity kind message`.
pub fn format_diagnostic(display: &str, diagnostic: &Diagnostic) -> String {
    format!(
        "{display}:{} {} {} {}",
        diagnostic.span.start.line,
        severity_label(diagnostic.severity),
        diagnostic.kind.code(),
        diagnostic.message
    )
}

/// `api.http: looks like httpYac, 3 hints, run `relay check api.http` for details`, `None` for
/// `JetBrains` files. `run` and `send` print it in human output only; `check` lists the hints.
pub fn dialect_summary(display: &str, parsed: &ParsedFile) -> Option<String> {
    let report = analyze(parsed);
    if report.dialect == Dialect::JetBrains {
        return None;
    }
    let count = report.hints.len();
    let noun = if count == 1 { "hint" } else { "hints" };
    Some(format!(
        "{display}: looks like {}, {count} {noun}, run `relay check {display}` for details",
        report.dialect.label()
    ))
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Hint => "hint",
    }
}

/// Prints `relay: <kind>: <message>` on stderr and returns the exit code of that kind.
pub fn fail(kind: &str, message: &str) -> u8 {
    eprintln!("relay: {kind}: {message}");
    exit_code_for_kind(kind)
}
