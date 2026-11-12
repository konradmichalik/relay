//! `relay check <paths...>`: parse and resolve every request without network access.
//!
//! Variables that response handlers set with `client.global.set` only exist
//! at run time. A missing variable is therefore reported as a warning, not an
//! error, when a handler of an earlier request in the same check (files in the
//! given order, as in `run`) contains `client.global.set("<name>"` with that
//! name. The scan is textual; computed names are not recognised.
//!
//! Files that look written for VS Code REST Client or httpYac get a line naming the dialect and
//! the portability hints of [`relay_core::dialect`]. Hints are warnings or hints, never errors,
//! so they do not change the exit code.

use std::collections::BTreeSet;
use std::path::PathBuf;

use clap::Args;
use relay_core::dialect::{Dialect, DialectReport, analyze};
use relay_core::paths::{PathError, trusted_path};
use relay_core::resolve::{ResolveContext, resolve};
use relay_core::runner::collect_http_files;
use relay_core::syntax::{HandlerKind, ParsedFile, Request, RequestStatus, parse_file};
use relay_core::{Diagnostic, DiagnosticKind, Severity};

use super::{EnvArgs, fail, format_diagnostic};
use crate::snippet::{self, Located};
use crate::style::Style;

const SET_GLOBAL: &str = "client.global.set(";

#[derive(Args)]
pub struct CheckArgs {
    /// Files or folders to check, in this order.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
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
    let mut provided = BTreeSet::new();
    let mut tally = Tally::default();
    let mut out = String::new();
    for file in &prepared {
        let dialect = analyze(&file.parsed);
        out.push_str(&dialect_line(file, &dialect, style));
        let mut diagnostics = lint_file(file, &mut provided);
        diagnostics.extend(dialect.hints);
        diagnostics.sort_by_key(|d| d.span.start.offset);
        for diagnostic in diagnostics {
            match diagnostic.severity {
                Severity::Error => tally.errors += 1,
                Severity::Warning => tally.warnings += 1,
                Severity::Hint => tally.hints += 1,
            }
            out.push_str(&render(file, &diagnostic, style));
        }
        tally.requests += file.parsed.requests.len();
    }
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
fn lint_file(file: &Prepared, provided: &mut BTreeSet<String>) -> Vec<Diagnostic> {
    let mut diagnostics = file.parsed.diagnostics.clone();
    for request in &file.parsed.requests {
        if request.status != RequestStatus::Invalid {
            diagnostics.extend(resolve_request(file, request, provided));
        }
        diagnostics.extend(scan_handlers(file, request, provided));
    }
    diagnostics.sort_by_key(|d| d.span.start.offset);
    diagnostics
}

fn resolve_request(
    file: &Prepared,
    request: &Request,
    provided: &BTreeSet<String>,
) -> Vec<Diagnostic> {
    match resolve(&file.parsed, request, &file.ctx) {
        Ok(resolved) => resolved.warnings,
        Err(diagnostics) => diagnostics
            .into_iter()
            .map(|d| downgrade_runtime_global(&file.parsed, d, provided))
            .map(downgrade_missing_token)
            .collect(),
    }
}

fn downgrade_runtime_global(
    parsed: &ParsedFile,
    diagnostic: Diagnostic,
    provided: &BTreeSet<String>,
) -> Diagnostic {
    let is_missing = diagnostic.kind == DiagnosticKind::MissingVariable
        && diagnostic.severity == Severity::Error;
    match root_name(parsed, &diagnostic) {
        Some(name) if is_missing && provided.contains(name) => Diagnostic {
            severity: Severity::Warning,
            message: format!(
                "{}; a response handler of an earlier request sets it at run time",
                diagnostic.message
            ),
            ..diagnostic
        },
        _ => diagnostic,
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

/// Collects the globals the request's handlers set; missing or untrusted handler files are errors.
fn scan_handlers(
    file: &Prepared,
    request: &Request,
    provided: &mut BTreeSet<String>,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for handler in &request.response_handlers {
        match &handler.kind {
            HandlerKind::Script { code } => provided.extend(set_globals(&code.value)),
            HandlerKind::File { path } => match read_handler(file, &path.value) {
                Ok(code) => provided.extend(set_globals(&code)),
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

/// Names in `client.global.set("name"`, `('name'` or `` (`name` ``.
fn set_globals(code: &str) -> Vec<String> {
    code.match_indices(SET_GLOBAL)
        .filter_map(|(idx, _)| {
            let rest = code[idx + SET_GLOBAL.len()..].trim_start();
            let quote = rest
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\'' | '`'))?;
            let rest = &rest[1..];
            rest.find(quote).map(|end| rest[..end].to_owned())
        })
        .collect()
}

/// One line `file:line severity kind message`, or a source snippet in rich style.
fn render(file: &Prepared, diagnostic: &Diagnostic, style: Style) -> String {
    if !style.rich {
        return format!("{}\n", format_diagnostic(&file.display, diagnostic));
    }
    snippet::render(
        &Located {
            file: &file.display,
            source: &file.parsed.source,
            span: diagnostic.span,
            kind: diagnostic.kind.code(),
            message: &diagnostic.message,
            severity: diagnostic.severity,
        },
        style,
    )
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
    fn global_names_are_read_from_set_calls() {
        assert_eq!(
            set_globals(
                "client.global.set(\"a\", 1);\nclient.global.set( 'b', x); client.global.set(name, 2)"
            ),
            ["a", "b"]
        );
    }

    #[test]
    fn root_names_ignore_paths_below_them() {
        let parsed = parse_file(Path::new("a.http"), "GET http://h/{{ tok.a[0] }}\n");
        let span = parsed.requests[0].url.variables[0].span;
        let diagnostic = Diagnostic::error(DiagnosticKind::MissingVariable, span, "x");

        assert_eq!(root_name(&parsed, &diagnostic), Some("tok"));
    }
}
