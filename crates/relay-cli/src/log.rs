//! `-L BASIC|HEADERS|VERBOSE`: each exchange above its result line, `>` for what was sent and
//! `<` for what came back, `|` for what the handlers logged. Values are masked by the runner
//! unless `--show-secrets`.
//!
//! `ijhttp` 2025.2 prints the request line at `BASIC` and adds headers and bodies at the higher
//! levels; `# @no-log` does not change its CLI log, so relay ignores it here as well. It prints
//! no `client.log` or `console.log` output at any level (probed 2026-11-12); relay shows it at
//! every level, because the log is where a user looks when a handler does not do what it should.

use std::fmt::Write as _;

use clap::ValueEnum;
use relay_core::report::{LoggedBody, RequestResult, ScriptPhase};
use relay_core::runner::Capture;

use crate::style::Style;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "UPPER")]
pub enum LogLevel {
    /// Request line and status.
    Basic,
    /// Plus headers.
    Headers,
    /// Plus bodies, cut at 64 KiB.
    Verbose,
}

impl LogLevel {
    /// What the runner has to keep for this level.
    pub fn capture(self) -> Capture {
        match self {
            Self::Basic => Capture::None,
            Self::Headers => Capture::Headers,
            Self::Verbose => Capture::Bodies,
        }
    }
}

/// The log lines of one result: pre-request handler output (`|`), the exchange, response
/// handler output. Only handler output when the request was never sent.
pub fn exchange(out: &mut String, result: &RequestResult, style: Style) {
    script_logs(out, result, ScriptPhase::PreRequest);
    let Some(request) = &result.request else {
        return;
    };
    let exchange = result.exchange.as_ref();
    let _ = writeln!(out, "  > {} {}", request.method, request.url);
    if let Some(exchange) = exchange {
        headers(out, '>', &exchange.request_headers);
        body(out, '>', exchange.request_body.as_ref());
    }
    let Some(response) = &result.response else {
        return;
    };
    let timing = style.dim(&format!("· {} ms", response.duration.as_millis()));
    let _ = writeln!(out, "  < {} {timing}", response.status);
    if let Some(exchange) = exchange {
        headers(out, '<', &exchange.response_headers);
        body(out, '<', exchange.response_body.as_ref());
    }
    script_logs(out, result, ScriptPhase::Response);
}

/// `client.log` and `console.log` output; `ijhttp` 2025.2 prints none of it at any level.
fn script_logs(out: &mut String, result: &RequestResult, phase: ScriptPhase) {
    let lines = result
        .logs
        .iter()
        .filter(|log| log.handler == phase)
        .flat_map(|log| log.message.lines());
    for line in lines {
        let _ = writeln!(out, "  | {line}");
    }
}

fn headers(out: &mut String, marker: char, headers: &[(String, String)]) {
    for (name, value) in headers {
        let _ = writeln!(out, "  {marker} {name}: {value}");
    }
}

fn body(out: &mut String, marker: char, body: Option<&LoggedBody>) {
    let Some(body) = body else {
        return;
    };
    let _ = writeln!(out, "  {marker}");
    let Some(text) = &body.text else {
        let _ = writeln!(out, "  {marker} (binary body, {} bytes)", body.size_bytes);
        return;
    };
    for line in text.lines() {
        let _ = writeln!(out, "  {marker} {line}");
    }
    if body.truncated {
        let _ = writeln!(
            out,
            "  {marker} … body cut, {} of {} bytes shown",
            text.len(),
            body.size_bytes
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(text: &str, size: usize) -> String {
        let mut out = String::new();
        body(
            &mut out,
            '<',
            Some(&LoggedBody {
                text: Some(text.to_owned()),
                size_bytes: size,
                truncated: size > text.len(),
            }),
        );
        out
    }

    #[test]
    fn bodies_are_prefixed_line_by_line() {
        assert_eq!(rendered("a\nb", 3), "  <\n  < a\n  < b\n");
    }

    #[test]
    fn cut_bodies_say_how_much_is_shown() {
        assert!(rendered("ab", 10).ends_with("  < … body cut, 2 of 10 bytes shown\n"));
    }
}
