//! `relay check <paths...>`: parse and resolve every request without network access.
//!
//! Variables that handlers set with `client.global.set` only exist at run
//! time. A missing variable is therefore reported as a warning, not an error,
//! when a handler of an earlier request in the same check (files in the given
//! order, as in `run`) or a pre-request handler of the request itself contains
//! `client.global.set("<name>"` with that name, or when a pre-request handler of
//! the request contains `request.variables.set("<name>"`. The scan is textual;
//! a computed `request.variables.set` name downgrades every missing variable of
//! that request, other computed names are not recognised.
//!
//! With `--spec`, every request that resolves is compared with its operation
//! ([`relay_core::spec::request_hints`]): unknown endpoints, missing required
//! parameters and body fields. These are warnings and never change the exit code.
//!
//! Files that look written for VS Code REST Client or httpYac get a line naming the dialect and
//! the portability hints of [`relay_core::dialect`]. Hints are warnings or hints, never errors,
//! so they do not change the exit code. A hint on the span of another diagnostic is printed as
//! that diagnostic's help instead of on its own. Environment files of those tools get a note
//! naming the `JetBrains` env files; their values are never read.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::Args;
use relay_core::dialect::{
    Dialect, DialectHint, DialectReport, Explained, analyze, explain, foreign_env_files,
};
use relay_core::paths::{PathError, trusted_path};
use relay_core::resolve::{ResolveContext, resolve};
use relay_core::runner::collect_http_files;
use relay_core::script::assigned_names;
use relay_core::spec::{Spec, request_hints};
use relay_core::syntax::{Handler, HandlerKind, ParsedFile, Request, RequestStatus, parse_file};
use relay_core::{Diagnostic, DiagnosticKind, Severity};

use super::{EnvArgs, fail, format_diagnostic};
use crate::snippet::{self, Located};
use crate::style::Style;

#[derive(Args)]
pub struct CheckArgs {
    /// Files or folders to check, in this order.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    /// Compare requests with this `OpenAPI` or Swagger file: unknown endpoints, missing
    /// required parameters and body fields (warnings).
    #[arg(long, value_name = "FILE")]
    spec: Option<PathBuf>,
    #[command(flatten)]
    env: EnvArgs,
}

struct Prepared {
    parsed: ParsedFile,
    ctx: ResolveContext,
    display: String,
}

#[derive(Default)]
struct Tally {
    requests: usize,
    errors: usize,
    warnings: usize,
    hints: usize,
}

pub fn execute(args: &CheckArgs, style: Style) -> u8 {
    let prepared = match prepare(args) {
        Ok(prepared) => prepared,
        Err(code) => return code,
    };
    let spec = match &args.spec {
        Some(path) => match super::spec::load(path, args.env.allow_outside_workspace) {
            Ok(spec) => Some(spec),
            Err(code) => return code,
        },
        None => None,
    };
    let mut provided = BTreeSet::new();
    let mut tally = Tally::default();
    let mut out = String::new();
    let mut roots = BTreeSet::new();
    let mut dotenv_dirs = BTreeSet::new();
    for file in &prepared {
        let dialect = analyze(&file.parsed);
        out.push_str(&dialect_line(file, &dialect, style));
        roots.insert(file.ctx.trust.workspace_root.clone());
        if reads_dotenv(&dialect) {
            let dir = file.parsed.path.parent().unwrap_or(Path::new("."));
            dotenv_dirs.insert(dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()));
        }
        let diagnostics = lint_file(file, &mut provided, spec.as_deref());
        for explained in explain(diagnostics, dialect.hints) {
            match explained.diagnostic.severity {
                Severity::Error => tally.errors += 1,
                Severity::Warning => tally.warnings += 1,
                Severity::Hint => tally.hints += 1,
            }
            out.push_str(&render(file, &explained, style));
        }
        tally.requests += file.parsed.requests.len();
    }
    out.push_str(&env_file_notes(&roots, &dotenv_dirs, style));
    if tally.requests == 0 && tally.errors == 0 {
        let paths: Vec<_> = args.paths.iter().map(|p| p.display().to_string()).collect();
        return fail(
            "usage.no_requests",
            &format!("no requests found in {}", paths.join(", ")),
        );
    }
    out.push_str(&summary(&tally));
    let _ = std::io::Write::write_all(&mut std::io::stdout().lock(), out.as_bytes());
    if tally.errors > 0 { 3 } else { 0 }
}

/// Reads every file and loads its env first, so usage errors come before any output.
fn prepare(args: &CheckArgs) -> Result<Vec<Prepared>, u8> {
    let files =
        collect_http_files(&args.paths).map_err(|error| fail(error.kind(), &error.to_string()))?;
    files
        .iter()
        .map(|path| {
            let display = path.display().to_string();
            let text = std::fs::read_to_string(path).map_err(|error| {
                fail(
                    "usage.unreadable_file",
                    &format!("cannot read {display}: {error}"),
                )
            })?;
            let ctx = args
                .env
                .context(path)
                .map_err(|error| fail(error.kind().code(), &error.to_string()))?;
            Ok(Prepared {
                parsed: parse_file(path, &text),
                ctx,
                display,
            })
        })
        .collect()
}

/// Parse diagnostics plus each request's resolve and handler diagnostics, in line order.
fn lint_file(
    file: &Prepared,
    provided: &mut BTreeSet<String>,
    spec: Option<&Spec>,
) -> Vec<Diagnostic> {
    let mut diagnostics = file.parsed.diagnostics.clone();
    for request in &file.parsed.requests {
        let (own, pre_diagnostics) = scan_pre_request(file, request);
        diagnostics.extend(pre_diagnostics);
        if request.status != RequestStatus::Invalid {
            diagnostics.extend(resolve_request(file, request, provided, &own, spec));
        }
        provided.extend(own.globals);
        diagnostics.extend(scan_handlers(file, &request.response_handlers, provided));
    }
    diagnostics.sort_by_key(|d| d.span.start.offset);
    diagnostics
}

/// What the request's own pre-request handlers set before it is resolved.
#[derive(Default)]
struct Own {
    globals: BTreeSet<String>,
    variables: BTreeSet<String>,
    any_variable: bool,
}

impl Own {
    fn sets(&self, name: &str) -> bool {
        self.any_variable || self.globals.contains(name) || self.variables.contains(name)
    }
}

fn scan_pre_request(file: &Prepared, request: &Request) -> (Own, Vec<Diagnostic>) {
    let mut own = Own::default();
    let diagnostics = for_each_handler(file, &request.pre_request_handlers, |code| {
        let assigned = assigned_names(code);
        own.globals.extend(assigned.globals);
        own.variables.extend(assigned.request_variables);
        own.any_variable |= assigned.computed_request_variable;
    });
    (own, diagnostics)
}

/// Resolve diagnostics, plus the spec's pre-send hints for a request that resolves.
fn resolve_request(
    file: &Prepared,
    request: &Request,
    provided: &BTreeSet<String>,
    own: &Own,
    spec: Option<&Spec>,
) -> Vec<Diagnostic> {
    match resolve(&file.parsed, request, &file.ctx) {
        Ok(resolved) => {
            let hints = spec.map(|spec| request_hints(spec, request, &resolved.request));
            resolved
                .warnings
                .into_iter()
                .chain(hints.into_iter().flatten())
                .collect()
        }
        Err(diagnostics) => diagnostics
            .into_iter()
            .map(|d| downgrade_runtime_value(&file.parsed, d, provided, own))
            .map(downgrade_missing_token)
            .collect(),
    }
}

fn downgrade_runtime_value(
    parsed: &ParsedFile,
    diagnostic: Diagnostic,
    provided: &BTreeSet<String>,
    own: &Own,
) -> Diagnostic {
    let is_missing = diagnostic.kind == DiagnosticKind::MissingVariable
        && diagnostic.severity == Severity::Error;
    let reason = match root_name(parsed, &diagnostic) {
        Some(name) if is_missing && own.sets(name) => {
            "a pre-request handler of this request sets it at run time"
        }
        Some(name) if is_missing && provided.contains(name) => {
            "a handler of an earlier request sets it at run time"
        }
        _ => return diagnostic,
    };
    Diagnostic {
        severity: Severity::Warning,
        message: format!("{}; {reason}", diagnostic.message),
        ..diagnostic
    }
}

/// `check` sends nothing, so it never acquires the tokens `{{$auth.*}}` needs.
fn downgrade_missing_token(diagnostic: Diagnostic) -> Diagnostic {
    if diagnostic.kind != DiagnosticKind::AuthFailed {
        return diagnostic;
    }
    Diagnostic {
        severity: Severity::Warning,
        message: format!(
            "{}; check does not fetch OAuth tokens, run does",
            diagnostic.message
        ),
        ..diagnostic
    }
}

/// `token` for a diagnostic on `{{token}}` or `{{token.access[0]}}`.
fn root_name<'a>(parsed: &'a ParsedFile, diagnostic: &Diagnostic) -> Option<&'a str> {
    let reference = parsed.source.get(diagnostic.span.range())?;
    let inner = reference.strip_prefix("{{")?.strip_suffix("}}")?.trim();
    let inner = inner.strip_prefix("$.").unwrap_or(inner);
    inner
        .split(['.', '['])
        .next()
        .filter(|name| !name.is_empty())
}

/// Collects the globals the handlers set; missing or untrusted handler files are errors.
fn scan_handlers(
    file: &Prepared,
    handlers: &[Handler],
    provided: &mut BTreeSet<String>,
) -> Vec<Diagnostic> {
    for_each_handler(file, handlers, |code| {
        provided.extend(assigned_names(code).globals);
    })
}

/// Calls `scan` with the code of every handler; missing or untrusted handler files are errors.
fn for_each_handler(
    file: &Prepared,
    handlers: &[Handler],
    mut scan: impl FnMut(&str),
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for handler in handlers {
        match &handler.kind {
            HandlerKind::Script { code } => scan(&code.value),
            HandlerKind::File { path } => match read_handler(file, &path.value) {
                Ok(code) => scan(&code),
                Err((kind, message)) => {
                    diagnostics.push(Diagnostic::error(kind, path.span, message));
                }
            },
        }
    }
    diagnostics
}

fn read_handler(file: &Prepared, relative: &str) -> Result<String, (DiagnosticKind, String)> {
    let trust = &file.ctx.trust;
    let dir = file.parsed.path.parent().unwrap_or(&trust.workspace_root);
    let path = dir.join(relative);
    let canonical = trusted_path(&path, &trust.workspace_root, trust.allow_outside_workspace)
        .map_err(|error| match error {
            PathError::Missing(error) => (
                DiagnosticKind::MissingFile,
                format!("handler file {relative}: {error}"),
            ),
            PathError::OutsideWorkspace => (
                DiagnosticKind::PathOutsideWorkspace,
                format!(
                    "handler file {relative} is outside the workspace; pass --allow-outside-workspace to use it"
                ),
            ),
        })?;
    std::fs::read_to_string(&canonical).map_err(|error| {
        (
            DiagnosticKind::UnreadableFile,
            format!("handler file {relative}: {error}"),
        )
    })
}

/// One line `file:line severity kind message` and an indented `help kind: message` line for a
/// folded hint, or a source snippet in rich style.
fn render(file: &Prepared, explained: &Explained, style: Style) -> String {
    let diagnostic = &explained.diagnostic;
    let hint = explained.hint.as_ref();
    if !style.rich {
        let help = hint.map_or_else(String::new, |hint| {
            format!("  help {}: {}\n", hint.kind.code(), hint.message)
        });
        return format!("{}\n{help}", format_diagnostic(&file.display, diagnostic));
    }
    snippet::render(
        &Located {
            file: &file.display,
            source: &file.parsed.source,
            span: diagnostic.span,
            kind: diagnostic.kind.code(),
            message: &diagnostic.message,
            severity: diagnostic.severity,
            help: hint.map(|hint| format!("{} ({})", hint.message, hint.kind.code())),
        },
        style,
    )
}

fn reads_dotenv(report: &DialectReport) -> bool {
    report
        .hints
        .iter()
        .any(|d| d.kind == DiagnosticKind::Dialect(DialectHint::RestClientDotenv))
}

/// `.vscode/settings.json: note dialect.rest_client.env_file …`, one line per file found.
fn env_file_notes(
    roots: &BTreeSet<PathBuf>,
    dotenv_dirs: &BTreeSet<PathBuf>,
    style: Style,
) -> String {
    let cwd = std::env::current_dir().and_then(std::fs::canonicalize).ok();
    let mut out = String::new();
    for found in &foreign_env_files(roots, dotenv_dirs) {
        let path = cwd
            .as_deref()
            .and_then(|cwd| found.path.strip_prefix(cwd).ok())
            .unwrap_or(&found.path);
        let line = format!("{}: note {} {}", path.display(), found.code, found.message);
        out.push_str(&style.dim(&line));
        out.push('\n');
    }
    out
}

/// `api.http: looks like httpYac (lines 3, 9)`, nothing for `JetBrains` files.
fn dialect_line(file: &Prepared, report: &DialectReport, style: Style) -> String {
    if report.dialect == Dialect::JetBrains {
        return String::new();
    }
    let lines: Vec<_> = report
        .evidence_lines()
        .iter()
        .map(ToString::to_string)
        .collect();
    let noun = if lines.len() == 1 { "line" } else { "lines" };
    let line = format!(
        "{}: looks like {} ({noun} {})",
        file.display,
        report.dialect.label(),
        lines.join(", ")
    );
    format!("{}\n", style.dim(&line))
}

fn summary(tally: &Tally) -> String {
    let plural = |n: usize, word: &str| {
        if n == 1 {
            format!("{n} {word}")
        } else {
            format!("{n} {word}s")
        }
    };
    let hints = if tally.hints > 0 {
        format!(", {}", plural(tally.hints, "hint"))
    } else {
        String::new()
    };
    format!(
        "{}, {}, {}{hints}\n",
        plural(tally.requests, "request"),
        plural(tally.errors, "error"),
        plural(tally.warnings, "warning")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn root_names_ignore_paths_below_them() {
        let parsed = parse_file(Path::new("a.http"), "GET http://h/{{ tok.a[0] }}\n");
        let span = parsed.requests[0].url.variables[0].span;
        let diagnostic = Diagnostic::error(DiagnosticKind::MissingVariable, span, "x");

        assert_eq!(root_name(&parsed, &diagnostic), Some("tok"));
    }
}
