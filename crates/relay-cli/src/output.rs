use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use relay_core::report::{CheckStatus, Outcome, RequestResult, ResultError, RunSummary};
use relay_core::spec::{SchemaCheck, SchemaOutcome};

use crate::log::{self, LogLevel};
use crate::snippet::{self, Located};
use crate::style::Style;

/// How the summary is drawn.
#[derive(Clone, Copy, Default)]
pub struct View {
    pub style: Style,
    pub log: Option<LogLevel>,
}

/// Summary laid out like the runner view: a header per file, one row per request, failed
/// checks expanded with their location. In plain style the text has no escape codes.
pub fn human(summary: &RunSummary, view: View) -> String {
    let mut out = String::new();
    let mut sources = Sources::default();
    for group in summary.results.chunk_by(|a, b| a.file == b.file) {
        let _ = writeln!(out, "{}", file_header(group, view.style));
        for result in group {
            if view.log.is_some() {
                log::exchange(&mut out, result, view.style);
            }
            write_result(&mut out, result, view.style);
            if let Some(error) = &result.error {
                let source = sources.get(summary, result);
                write_error(&mut out, result, error, source, view.style);
            }
        }
    }
    let _ = writeln!(out, "{}", totals(summary, view.style));
    if summary.cancelled {
        let line = format!("cancelled, {} not run", plural(summary.not_run, "request"));
        let _ = writeln!(out, "{}", view.style.warn(&line));
    }
    out
}

/// `.http` texts read again for snippets, once per file.
#[derive(Default)]
struct Sources(BTreeMap<PathBuf, Option<String>>);

impl Sources {
    fn get(&mut self, summary: &RunSummary, result: &RequestResult) -> Option<&str> {
        self.0
            .entry(result.file.clone())
            .or_insert_with(|| std::fs::read_to_string(summary.workspace.join(&result.file)).ok())
            .as_deref()
    }
}

fn file_header(group: &[RequestResult], style: Style) -> String {
    let time: Duration = group
        .iter()
        .filter_map(|r| r.response.as_ref().map(|resp| resp.duration))
        .sum();
    format!(
        "{}  {}  {}",
        group[0].file.display(),
        plural(group.len(), "request"),
        style.dim(&format!("{} ms", time.as_millis()))
    )
}

fn write_result(out: &mut String, result: &RequestResult, style: Style) {
    let glyph = match result.outcome() {
        Outcome::Passed => style.ok("✓"),
        Outcome::Failed => style.risk("✕"),
        Outcome::TransportError | Outcome::ParseError => style.risk("!"),
    };
    let name = label(result);
    let mut line = match &result.request {
        Some(request) => format!("  {glyph} {}  {name}", request.method),
        None => format!("  {glyph} {name}"),
    };
    if let Some(response) = &result.response {
        let _ = write!(
            line,
            "  {} · {} · {}",
            response.status,
            style.dim(&format!("{} ms", response.duration.as_millis())),
            plural(result.checks.len(), "check")
        );
    }
    let _ = writeln!(out, "{line}");
    let location = |line: Option<usize>| line.map(|l| format!("{}:{l}", result.file.display()));
    for warning in &result.warnings {
        let _ = writeln!(
            out,
            "      {}: {}",
            style.warn(&format!("⚠ {}", warning.kind)),
            warning.message
        );
        let _ = writeln!(out, "        at {}:{}", result.file.display(), warning.line);
    }
    if let Some(schema) = &result.schema {
        write_schema(out, schema, style);
    }
    for check in result
        .checks
        .iter()
        .filter(|c| c.status == CheckStatus::Failed)
    {
        let message = check.message.as_deref().unwrap_or("failed");
        let _ = writeln!(
            out,
            "      {} “{}” failed: {message}",
            style.risk("✕"),
            check.name
        );
        if let Some(at) = location(check.line) {
            let _ = writeln!(out, "        at {at}");
        }
    }
}

/// Spec findings under the request: what differs and where in the body.
fn write_schema(out: &mut String, schema: &SchemaCheck, style: Style) {
    if let Some(finding) = schema.finding() {
        let summary = match schema.outcome {
            SchemaOutcome::Deviates => {
                let count = schema.deviations.len() + schema.more_deviations;
                let subject = [
                    schema.operation.as_ref().map(ToString::to_string),
                    schema.response.clone(),
                    schema.schema_name.clone(),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
                format!("{} ({subject})", plural(count, "schema deviation"))
            }
            _ => finding,
        };
        let _ = writeln!(out, "      {}: {summary}", style.warn("⚠ schema"));
        for deviation in &schema.deviations {
            let _ = writeln!(out, "        {}", deviation.message());
        }
        if schema.more_deviations > 0 {
            let _ = writeln!(out, "        … {} more", schema.more_deviations);
        }
    } else if schema.outcome == SchemaOutcome::Skipped
        && let Some(note) = &schema.note
    {
        let _ = writeln!(
            out,
            "      {}",
            style.dim(&format!("schema not checked: {note}"))
        );
    }
}

/// A source snippet in rich style when the error has a location, else kind, message and line.
fn write_error(
    out: &mut String,
    result: &RequestResult,
    error: &ResultError,
    source: Option<&str>,
    style: Style,
) {
    if style.rich
        && let (Some(span), Some(source)) = (error.location, source)
    {
        let file = result.file.display().to_string();
        let rendered = snippet::render(
            &Located {
                file: &file,
                source,
                span,
                kind: &error.kind,
                message: without_line(&error.message),
                severity: relay_core::Severity::Error,
                help: None,
            },
            style,
        );
        for line in rendered.lines() {
            let _ = writeln!(out, "      {line}");
        }
        return;
    }
    let _ = writeln!(out, "      {}: {}", style.risk(&error.kind), error.message);
    let _ = writeln!(out, "        at {}:{}", result.file.display(), result.line);
}

/// `line 3: message` without the line, which the snippet shows.
fn without_line(message: &str) -> &str {
    message
        .strip_prefix("line ")
        .and_then(|rest| rest.split_once(": "))
        .filter(|(line, _)| line.chars().all(|c| c.is_ascii_digit()))
        .map_or(message, |(_, rest)| rest)
}

fn totals(summary: &RunSummary, style: Style) -> String {
    let count = |outcome: Outcome| {
        summary
            .results
            .iter()
            .filter(|r| r.outcome() == outcome)
            .count()
    };
    let errors = count(Outcome::TransportError) + count(Outcome::ParseError);
    // Only runs with `--spec` have schema results; others keep the line unchanged.
    let findings = summary.results.iter().any(|r| r.schema.is_some()).then(|| {
        let found = summary
            .results
            .iter()
            .filter(|r| r.schema.as_ref().is_some_and(|s| s.outcome.is_finding()))
            .count();
        format!(" · {}", plural(found, "schema finding"))
    });
    format!(
        "{} · {} passed · {} failed · {}{} · {}",
        plural(summary.results.len(), "request"),
        count(Outcome::Passed),
        count(Outcome::Failed),
        plural(errors, "error"),
        findings.unwrap_or_default(),
        style.dim(&format!("{:.1} s", summary.duration.as_secs_f64()))
    )
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// The request key from the id: the name, `name#n` for duplicates, `#n` for unnamed requests.
fn label(result: &RequestResult) -> String {
    let prefix = format!("{}#", result.file.display());
    let key = result.id.strip_prefix(&prefix).unwrap_or(&result.id);
    match &result.name {
        Some(name) if name == key => name.clone(),
        Some(_) => key.to_owned(),
        None => format!("#{key}"),
    }
}
