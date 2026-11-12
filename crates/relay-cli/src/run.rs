pub(crate) mod guard;
mod interrupt;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::{Args, ValueEnum};
use relay_core::RequestOptions;
use relay_core::engine::HttpEngine;
use relay_core::report::{RunSummary, exit_code, to_json, to_junit};
use relay_core::resolve::AllowEnv;
use relay_core::runner::{
    CancelToken, DEFAULT_PRODUCTION_PATTERN, ProductionPattern, RunError, RunOptions, Runner,
    collect_http_files,
};
use relay_core::spec::Spec;
use relay_core::syntax::parse_file;

use crate::commands::dialect_summary;
use crate::log::LogLevel;
use crate::network::NetworkArgs;
use crate::output::View;
use crate::style::Style;
use crate::{EXIT_USAGE, output, report_file};

/// Flags shared with `ijhttp` keep its names, so CI scripts can swap the binary.
// Each bool is an independent command-line switch; grouping them would only obscure clap's mapping.
#[allow(clippy::struct_excessive_bools)]
#[derive(Args)]
pub struct RunArgs {
    /// Files or folders to run, in this order.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    /// Environment name from the env files.
    #[arg(short = 'e', long = "env")]
    env: Option<String>,
    /// Public env file instead of the lookup next to the `.http` file.
    #[arg(short = 'v', long)]
    env_file: Option<PathBuf>,
    /// Private env file instead of the lookup next to the `.http` file.
    #[arg(short = 'p', long)]
    private_env_file: Option<PathBuf>,
    /// Variable as `name=value`, repeatable.
    #[arg(short = 'V', long = "env-variables", value_parser = parse_variable)]
    variables: Vec<(String, String)>,
    /// Private variable as `name=value`, repeatable.
    #[arg(short = 'P', long = "private-env-variables", value_parser = parse_variable)]
    private_variables: Vec<(String, String)>,
    /// Write a report; without a value `junit`.
    #[arg(short = 'r', long, value_enum, num_args = 0..=1, default_missing_value = "junit")]
    report: Option<ReportFormat>,
    /// Folder for `--report`.
    #[arg(long, default_value = "reports")]
    report_dir: PathBuf,
    /// Print the JSON report to stdout instead of the human summary.
    #[arg(long)]
    json: bool,
    /// Allow `{{$env.NAME}}`: all variables, or a comma-separated list of names.
    #[arg(long, num_args = 0..=1, default_missing_value = "*", value_name = "NAMES")]
    allow_env: Option<String>,
    /// Allow body and handler files outside the workspace.
    #[arg(long)]
    allow_outside_workspace: bool,
    /// Send writing requests to a production environment without asking.
    #[arg(long)]
    yes: bool,
    /// Words that mark an environment as production, `|`-separated, each matched as a whole word.
    #[arg(
        long,
        value_name = "WORDS",
        value_parser = ProductionPattern::parse,
        default_value = DEFAULT_PRODUCTION_PATTERN
    )]
    production_pattern: ProductionPattern,
    /// Show values from the private env file, `-P` and `$env.*` instead of `***`.
    #[arg(long)]
    show_secrets: bool,
    /// Stop after the first request that does not pass.
    #[arg(long)]
    bail: bool,
    /// Compare each response with this `OpenAPI` or Swagger file; deviations are warnings.
    #[arg(long, value_name = "FILE")]
    spec: Option<PathBuf>,
    /// Schema deviations and undocumented status codes fail the request (exit 1).
    #[arg(long, requires = "spec")]
    spec_strict: bool,
    /// Log each request and response above its result: BASIC, HEADERS or VERBOSE.
    #[arg(short = 'L', long = "log-level", value_enum, ignore_case = true)]
    log_level: Option<LogLevel>,
    #[command(flatten)]
    network: NetworkArgs,
    /// Accepted for `ijhttp` scripts; relay has no progress bar.
    #[arg(long = "no-progress", hide = true)]
    _no_progress: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ReportFormat {
    Junit,
    Json,
}

fn parse_variable(raw: &str) -> Result<(String, String), String> {
    raw.split_once('=')
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| format!("expected name=value, got `{raw}`"))
}

pub fn execute(args: &RunArgs, style: Style) -> u8 {
    let request_defaults = match args.network.request_defaults() {
        Ok(defaults) => defaults,
        Err(error) => return crate::commands::fail(error.kind, &error.message),
    };
    let dialects = if args.json {
        String::new()
    } else {
        dialect_lines(&args.paths, style)
    };
    let spec = match &args.spec {
        Some(path) => match crate::commands::spec::load(path, args.allow_outside_workspace) {
            Ok(spec) => Some(spec),
            Err(code) => return code,
        },
        None => None,
    };
    match run(args, spec, request_defaults) {
        Ok(summary) => finish(args, &summary, &dialects, style),
        Err(error) => {
            eprintln!("relay: {error}");
            exit_code_for(&error)
        }
    }
}

/// `docs/implementation.md` §9: the kind prefix decides the exit code.
fn exit_code_for(error: &RunError) -> u8 {
    let kind = error.kind();
    if kind.starts_with("usage.") {
        EXIT_USAGE
    } else if kind.starts_with("transport.") {
        2
    } else {
        3
    }
}

fn run(
    args: &RunArgs,
    spec: Option<Arc<Spec>>,
    request_defaults: RequestOptions,
) -> Result<RunSummary, RunError> {
    let files = collect_http_files(&args.paths)?;
    let workspace = workspace_root(args.paths.first().map_or(Path::new("."), PathBuf::as_path));
    let cancel = CancelToken::default();
    let runner = Runner::new(
        engine()?,
        RunOptions {
            cancel: cancel.clone(),
            spec,
            spec_strict: args.spec_strict,
            request_defaults,
            ..options(args, workspace)
        },
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| RunError::Setup(format!("async runtime: {error}")))?;
    let plan = runner.plan(&files)?;
    guard::check(
        args.env.as_deref(),
        &args.production_pattern,
        plan.writing_methods(),
        args.yes,
        guard::ask_on_terminal,
    )?;
    let summary = runtime.block_on(interrupt::cancellable(cancel, runner.execute(plan)));
    if summary.results.is_empty() && !summary.cancelled {
        return Err(RunError::NoRequests {
            paths: args.paths.clone(),
        });
    }
    Ok(summary)
}

fn engine() -> Result<HttpEngine, RunError> {
    HttpEngine::new().map_err(|error| RunError::Setup(error.to_string()))
}

fn options(args: &RunArgs, workspace_root: PathBuf) -> RunOptions {
    let to_map = |pairs: &[(String, String)]| pairs.iter().cloned().collect::<BTreeMap<_, _>>();
    RunOptions {
        environment: args.env.clone(),
        public_env_file: args.env_file.clone(),
        private_env_file: args.private_env_file.clone(),
        cli_variables: to_map(&args.variables),
        cli_private_variables: to_map(&args.private_variables),
        allow_env: allow_env(args.allow_env.as_deref()),
        allow_outside_workspace: args.allow_outside_workspace,
        show_secrets: args.show_secrets,
        capture: args.log_level.map(LogLevel::capture).unwrap_or_default(),
        bail: args.bail,
        ..RunOptions::new(workspace_root)
    }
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

/// Nearest folder with a `.git` entry above the first path, else that path's folder.
fn workspace_root(first: &Path) -> PathBuf {
    let absolute = first.canonicalize().unwrap_or_else(|_| first.to_path_buf());
    let start = if absolute.is_dir() {
        absolute
    } else {
        absolute
            .parent()
            .map_or(absolute.clone(), Path::to_path_buf)
    };
    start
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .map_or(start.clone(), Path::to_path_buf)
}

/// One line per file that looks written for another tool, for the human output only:
/// JSON and `JUnit` stay as `ijhttp` would write them.
fn dialect_lines(paths: &[PathBuf], style: Style) -> String {
    let Ok(files) = collect_http_files(paths) else {
        return String::new();
    };
    let mut out = String::new();
    for line in files.iter().filter_map(|path| {
        let text = std::fs::read_to_string(path).ok()?;
        dialect_summary(&path.display().to_string(), &parse_file(path, &text))
    }) {
        out.push_str(&style.dim(&line));
        out.push('\n');
    }
    out
}

fn finish(args: &RunArgs, summary: &RunSummary, dialects: &str, style: Style) -> u8 {
    if let Some(format) = args.report
        && let Err(error) = write_report(&args.report_dir, format, summary)
    {
        eprintln!("relay: cannot write report: {error}");
        return EXIT_USAGE;
    }
    let text = if args.json {
        format!("{:#}\n", to_json(summary))
    } else {
        let view = View {
            style,
            log: args.log_level,
        };
        let mut text = format!("{dialects}{}", output::human(summary, view));
        if let Some(format) = args.report {
            let path = args.report_dir.join(report_name(format));
            let _ = writeln!(text, "Report: {}", path.display());
        }
        text
    };
    // A closed pipe (`relay run … | head`) is the reader's choice, not an error of the run.
    let _ = std::io::Write::write_all(&mut std::io::stdout().lock(), text.as_bytes());
    exit_code(summary)
}

fn write_report(dir: &Path, format: ReportFormat, summary: &RunSummary) -> std::io::Result<()> {
    let content = match format {
        ReportFormat::Junit => to_junit(summary),
        ReportFormat::Json => format!("{:#}\n", to_json(summary)),
    };
    report_file::write(dir, report_name(format), &content)
}

fn report_name(format: ReportFormat) -> &'static str {
    match format {
        ReportFormat::Junit => "report.xml",
        ReportFormat::Json => "report.json",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_errors_exit_with_the_transport_code() {
        assert_eq!(exit_code_for(&RunError::Setup("tls".to_owned())), 2);
    }

    #[test]
    fn unreadable_files_stay_usage_errors() {
        let error = RunError::Read {
            path: PathBuf::from("api.http"),
            source: std::io::Error::other("gone"),
        };
        assert_eq!(exit_code_for(&error), EXIT_USAGE);
    }

    #[test]
    fn empty_runs_are_usage_errors() {
        let error = RunError::NoRequests {
            paths: vec![PathBuf::from("a"), PathBuf::from("b.http")],
        };
        assert_eq!(error.kind(), "usage.no_requests");
        assert_eq!(error.to_string(), "no requests found in a, b.http");
        assert_eq!(exit_code_for(&error), EXIT_USAGE);
    }
}
