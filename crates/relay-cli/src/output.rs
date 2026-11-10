use std::fmt::Write as _;
use std::time::Duration;

use relay_core::report::{CheckStatus, Outcome, RequestResult, RunSummary};

/// Plain-text summary laid out like the runner view: a header per file, one row
/// per request, failed checks expanded with their location.
pub fn human(summary: &RunSummary) -> String {
    let mut out = String::new();
    for group in summary.results.chunk_by(|a, b| a.file == b.file) {
        let _ = writeln!(out, "{}", file_header(group));
        for result in group {
            write_result(&mut out, result);
        }
    }
    let _ = writeln!(out, "{}", totals(summary));
    out
}

fn file_header(group: &[RequestResult]) -> String {
    let time: Duration = group
        .iter()
        .filter_map(|r| r.response.as_ref().map(|resp| resp.duration))
        .sum();
    format!(
        "{}  {}  {} ms",
        group[0].file.display(),
        plural(group.len(), "request"),
        time.as_millis()
    )
}

fn write_result(out: &mut String, result: &RequestResult) {
    let glyph = match result.outcome() {
        Outcome::Passed => '✓',
        Outcome::Failed => '✕',
        Outcome::TransportError | Outcome::ParseError => '!',
    };
    let name = label(result);
    let mut line = match &result.request {
        Some(request) => format!("  {glyph} {}  {name}", request.method),
        None => format!("  {glyph} {name}"),
    };
    if let Some(response) = &result.response {
        let _ = write!(
            line,
            "  {} · {} ms · {}",
            response.status,
            response.duration.as_millis(),
            plural(result.checks.len(), "check")
        );
    }
    let _ = writeln!(out, "{line}");
    let location = |line: Option<usize>| line.map(|l| format!("{}:{l}", result.file.display()));
    for warning in &result.warnings {
        let _ = writeln!(out, "      ⚠ {}: {}", warning.kind, warning.message);
        let _ = writeln!(out, "        at {}:{}", result.file.display(), warning.line);
    }
    for check in result
        .checks
        .iter()
        .filter(|c| c.status == CheckStatus::Failed)
    {
        let message = check.message.as_deref().unwrap_or("failed");
        let _ = writeln!(out, "      ✕ “{}” failed: {message}", check.name);
        if let Some(at) = location(check.line) {
            let _ = writeln!(out, "        at {at}");
        }
    }
    if let Some(error) = &result.error {
        let _ = writeln!(out, "      {}: {}", error.kind, error.message);
        let _ = writeln!(out, "        at {}:{}", result.file.display(), result.line);
    }
}

fn totals(summary: &RunSummary) -> String {
    let count = |outcome: Outcome| {
        summary
            .results
            .iter()
            .filter(|r| r.outcome() == outcome)
            .count()
    };
    let errors = count(Outcome::TransportError) + count(Outcome::ParseError);
    format!(
        "{} · {} passed · {} failed · {} · {:.1} s",
        plural(summary.results.len(), "request"),
        count(Outcome::Passed),
        count(Outcome::Failed),
        plural(errors, "error"),
        summary.duration.as_secs_f64()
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
