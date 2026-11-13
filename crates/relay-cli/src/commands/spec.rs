//! `relay spec coverage` and the `--spec` flag of `run` and `check`.
//!
//! `run` and `check` use a spec only when `--spec` names one, so a CI result never
//! changes because a file appeared in the repository. `spec coverage` is about the
//! spec itself and looks for one below the first path when `--spec` is missing.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::{Args, Subcommand};
use relay_core::runner::{collect_http_files, trust_root};
use relay_core::spec::{
    CoverageRequest, LoadOptions, Spec, coverage, coverage_requests, detect, load_file,
};
use relay_core::syntax::parse_file;

use super::{EnvArgs, fail};
use crate::style::Style;

#[derive(Args)]
pub struct SpecArgs {
    #[command(subcommand)]
    command: SpecCommand,
}

#[derive(Subcommand)]
enum SpecCommand {
    /// List the spec's operations with and without requests.
    Coverage(CoverageArgs),
}

#[derive(Args)]
pub struct CoverageArgs {
    /// Files or folders with `.http` files; default the current folder.
    paths: Vec<PathBuf>,
    /// The `OpenAPI` or Swagger file; without it, the one spec found below the first path.
    #[arg(long, value_name = "FILE")]
    spec: Option<PathBuf>,
    /// Print the coverage as JSON.
    #[arg(long)]
    json: bool,
    #[command(flatten)]
    env: EnvArgs,
}

pub fn execute(args: &SpecArgs, style: Style) -> u8 {
    match &args.command {
        SpecCommand::Coverage(args) => run_coverage(args, style),
    }
}

/// Loads `path` for `--spec`; a spec that cannot be used is a usage error (exit 64).
/// Problems that leave the rest usable go to stderr.
pub fn load(path: &Path, allow_outside_workspace: bool) -> Result<Arc<Spec>, u8> {
    let options = LoadOptions {
        allow_outside_workspace,
        ..LoadOptions::new(trust_root(path))
    };
    let spec = load_file(path, &options)
        .map_err(|error| fail("usage.invalid_spec", &error.to_string()))?;
    for diagnostic in &spec.diagnostics {
        eprintln!("relay: {}: {diagnostic}", diagnostic.kind.code());
    }
    Ok(Arc::new(spec))
}

fn run_coverage(args: &CoverageArgs, style: Style) -> u8 {
    let paths = if args.paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        args.paths.clone()
    };
    let spec_path = match &args.spec {
        Some(path) => path.clone(),
        None => match find_spec(&paths[0], args.env.allow_outside_workspace) {
            Ok(path) => path,
            Err(code) => return code,
        },
    };
    let spec = match load(&spec_path, args.env.allow_outside_workspace) {
        Ok(spec) => spec,
        Err(code) => return code,
    };
    let requests = match requests(&paths, &args.env) {
        Ok(requests) => requests,
        Err(code) => return code,
    };
    let result = coverage(&spec, requests);
    let display = spec_path.display().to_string();
    let text = if args.json {
        format!("{:#}\n", result.to_json(&spec, &display))
    } else {
        human(&spec, &result, &display, style)
    };
    let _ = std::io::Write::write_all(&mut std::io::stdout().lock(), text.as_bytes());
    0
}

/// The one spec below `start`'s workspace; none or several are usage errors. A symlink that
/// leads out of the workspace counts only with `--allow-outside-workspace`.
fn find_spec(start: &Path, allow_outside_workspace: bool) -> Result<PathBuf, u8> {
    let root = if start.is_dir() {
        start.canonicalize().unwrap_or_else(|_| start.to_path_buf())
    } else {
        trust_root(start)
    };
    let (found, outside): (Vec<_>, Vec<_>) = detect(&root)
        .into_iter()
        .partition(|file| allow_outside_workspace || !file.outside_root);
    match found.as_slice() {
        [only] => Ok(only.path.clone()),
        [] if !outside.is_empty() => Err(fail(
            "usage.no_spec",
            &format!(
                "{} resolves outside the workspace; pass --allow-outside-workspace or --spec",
                outside[0].relative.display()
            ),
        )),
        [] => Err(fail(
            "usage.no_spec",
            &format!(
                "no OpenAPI or Swagger file found below {}; pass --spec",
                root.display()
            ),
        )),
        several => {
            let names: Vec<String> = several
                .iter()
                .map(|file| file.relative.display().to_string())
                .collect();
            Err(fail(
                "usage.ambiguous_spec",
                &format!(
                    "several specs found, pass one with --spec: {}",
                    names.join(", ")
                ),
            ))
        }
    }
}

fn requests(paths: &[PathBuf], env: &EnvArgs) -> Result<Vec<CoverageRequest>, u8> {
    let files =
        collect_http_files(paths).map_err(|error| fail(error.kind(), &error.to_string()))?;
    let mut requests = Vec::new();
    for path in &files {
        // The default `.` would otherwise prefix every file with `./`.
        let display = path.strip_prefix(".").unwrap_or(path).display().to_string();
        let text = std::fs::read_to_string(path).map_err(|error| {
            fail(
                "usage.unreadable_file",
                &format!("cannot read {display}: {error}"),
            )
        })?;
        let ctx = env
            .context(path)
            .map_err(|error| fail(error.kind().code(), &error.to_string()))?;
        requests.extend(coverage_requests(&parse_file(path, &text), &display, &ctx));
    }
    Ok(requests)
}

fn human(spec: &Spec, result: &relay_core::spec::Coverage, file: &str, style: Style) -> String {
    let mut out = String::new();
    let title = spec.title.as_deref().unwrap_or(file);
    let _ = writeln!(
        out,
        "{title}  {}",
        style.dim(&format!(
            "{} of {} operations have requests",
            result.covered(),
            result.total()
        ))
    );
    for op in &result.operations {
        let operation = &spec.operations[op.operation];
        let name = format!("{} {}", operation.method, operation.path);
        match op.requests.first() {
            Some(first) => {
                let more = match op.requests.len() {
                    1 => String::new(),
                    n => format!(" (+{})", n - 1),
                };
                let at = format!("{}:{}{more}", first.file, first.line);
                let _ = writeln!(out, "  {} {name}  {}", style.ok("✓"), style.dim(&at));
            }
            None => {
                let _ = writeln!(out, "  {} {name}", style.dim("·"));
            }
        }
    }
    if !result.not_in_spec.is_empty() {
        let _ = writeln!(out, "Not in spec");
        for request in &result.not_in_spec {
            let at = format!("{}:{}", request.file, request.line);
            let _ = writeln!(
                out,
                "  {} {}  {}",
                request.method,
                request.url,
                style.dim(&at)
            );
        }
    }
    out
}
