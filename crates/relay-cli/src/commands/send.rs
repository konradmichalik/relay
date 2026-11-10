//! `relay send <file>#<key> | <file>:<line>`: resolve one request and send it.
//!
//! Response handlers are not run: `send` shows a response, it does not test
//! it, and `client.global` values would not outlive the process anyway.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use clap::Args;
use relay_core::engine::{Engine, HttpEngine};
use relay_core::resolve::{Resolved, resolve};
use relay_core::runner::{DEFAULT_PRODUCTION_PATTERN, ProductionPattern, is_writing};
use relay_core::syntax::{ParsedFile, Request, RequestStatus, parse_file};
use relay_core::{Response, Severity, curl};

use super::{EnvArgs, fail, format_diagnostic};
use crate::run::guard;

#[derive(Args)]
pub struct SendArgs {
    /// The request: `file#name`, `file#3` (position), `file:12` (line), or a file with one request.
    target: String,
    #[command(flatten)]
    env: EnvArgs,
    /// Print only the response body bytes, unchanged, for piping.
    #[arg(long, conflicts_with = "as_curl")]
    raw: bool,
    /// Print the equivalent `curl` command instead of sending.
    #[arg(long)]
    as_curl: bool,
    /// Send a writing request to a production environment without asking.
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
}

/// How the target names a request inside its file.
#[derive(Debug, PartialEq, Eq)]
enum Selector {
    Key(String),
    Line(usize),
    /// No key: the file must contain exactly one request.
    Only,
}

pub fn execute(args: &SendArgs) -> u8 {
    let (path, selector) = parse_target(&args.target);
    let display = path.display().to_string();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            return fail(
                "usage.unreadable_file",
                &format!("cannot read {display}: {error}"),
            );
        }
    };
    let parsed = parse_file(&path, &text);
    let request = match select(&parsed, &selector) {
        Ok(request) => request,
        Err((kind, message)) => return fail(kind, &format!("{display}: {message}")),
    };
    let resolved = match resolve_request(args, &parsed, request, &display) {
        Ok(resolved) => resolved,
        Err(code) => return code,
    };
    if args.as_curl {
        return print_curl(&resolved);
    }
    let method = &resolved.request.method;
    let writing = if is_writing(method) {
        vec![method.to_uppercase()]
    } else {
        Vec::new()
    };
    if let Err(error) = guard::check(
        args.env.env.as_deref(),
        &args.production_pattern,
        writing,
        args.yes,
        guard::ask_on_terminal,
    ) {
        return fail(error.kind(), &error.to_string());
    }
    match send(&resolved) {
        Ok(response) => print_response(&response, args.raw),
        Err((kind, message)) => fail(kind, &message),
    }
}

/// `api.http#login`, `api.http:12` or `api.http`. The file part must exist,
/// so a `#` or `:` inside a file name still works.
fn parse_target(raw: &str) -> (PathBuf, Selector) {
    if let Some((file, line)) = raw.rsplit_once(':')
        && let Ok(line) = line.parse::<usize>()
        && !Path::new(raw).exists()
    {
        return (PathBuf::from(file), Selector::Line(line));
    }
    for (idx, _) in raw.match_indices('#') {
        if Path::new(&raw[..idx]).is_file() {
            return (
                PathBuf::from(&raw[..idx]),
                Selector::Key(raw[idx + 1..].to_owned()),
            );
        }
    }
    (PathBuf::from(raw), Selector::Only)
}

type SelectError = (&'static str, String);

fn select<'a>(parsed: &'a ParsedFile, selector: &Selector) -> Result<&'a Request, SelectError> {
    let requests = &parsed.requests;
    match selector {
        Selector::Only => match requests.as_slice() {
            [] => Err(("usage.no_requests", "no requests found".to_owned())),
            [only] => Ok(only),
            _ => Err(ambiguous("the file has several requests", requests.iter())),
        },
        Selector::Line(line) => requests
            .iter()
            .rfind(|r| r.span.start.line <= *line && *line <= r.span.end.line)
            .ok_or_else(|| unknown(&format!("no request at line {line}"), parsed)),
        Selector::Key(key) => select_key(parsed, key),
    }
}

/// Exact key first (`login`, `login#2`, `#3`), then a position (`3`), then a duplicated name.
fn select_key<'a>(parsed: &'a ParsedFile, key: &str) -> Result<&'a Request, SelectError> {
    if let Some(request) = parsed.request(key) {
        return Ok(request);
    }
    if let Ok(position) = key.trim_start_matches('#').parse::<usize>()
        && let Some(request) = parsed.requests.iter().find(|r| r.position == position)
    {
        return Ok(request);
    }
    let named: Vec<_> = parsed
        .requests
        .iter()
        .filter(|r| display_name(r) == Some(key))
        .collect();
    if named.is_empty() {
        Err(unknown(&format!("no request `{key}`"), parsed))
    } else {
        Err(ambiguous(
            &format!("several requests are named `{key}`"),
            named.into_iter(),
        ))
    }
}

fn display_name(request: &Request) -> Option<&str> {
    request
        .name
        .as_ref()
        .or(request.title.as_ref())
        .map(|n| n.value.as_str())
}

fn unknown(message: &str, parsed: &ParsedFile) -> SelectError {
    (
        "usage.unknown_request",
        format!("{message}; {}", candidates(parsed.requests.iter())),
    )
}

fn ambiguous<'a>(message: &str, requests: impl Iterator<Item = &'a Request>) -> SelectError {
    (
        "usage.ambiguous_request",
        format!("{message}; {}", candidates(requests)),
    )
}

fn candidates<'a>(requests: impl Iterator<Item = &'a Request>) -> String {
    let mut text = String::from("candidates:");
    for request in requests {
        let _ = write!(
            text,
            "\n  {} (line {})",
            request.key, request.span.start.line
        );
    }
    text
}

/// Env, parse and resolve problems; returns the exit code on failure.
fn resolve_request(
    args: &SendArgs,
    parsed: &ParsedFile,
    request: &Request,
    display: &str,
) -> Result<Resolved, u8> {
    let ctx = args
        .env
        .context(&parsed.path)
        .map_err(|error| fail(error.kind().code(), &error.to_string()))?;
    if request.status == RequestStatus::Invalid {
        let block = request.span.range();
        for diagnostic in parsed
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error && block.contains(&d.span.start.offset))
        {
            eprintln!("{}", format_diagnostic(display, diagnostic));
        }
        return Err(3);
    }
    match resolve(parsed, request, &ctx) {
        Ok(resolved) => {
            for warning in &resolved.warnings {
                eprintln!("{}", format_diagnostic(display, warning));
            }
            Ok(resolved)
        }
        Err(diagnostics) => {
            for diagnostic in &diagnostics {
                eprintln!("{}", format_diagnostic(display, diagnostic));
            }
            Err(3)
        }
    }
}

fn print_curl(resolved: &Resolved) -> u8 {
    if resolved.variables.iter().any(|v| v.source.is_secret()) {
        eprintln!(
            "relay: note: the command contains secret values (private env, -P or $env.*); do not share it"
        );
    }
    write_stdout(curl::to_curl(&resolved.request).as_bytes());
    0
}

fn send(resolved: &Resolved) -> Result<Response, (&'static str, String)> {
    let engine = HttpEngine::new().map_err(|error| ("transport.setup", error.message))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| ("transport.setup", format!("async runtime: {error}")))?;
    runtime
        .block_on(engine.send(&resolved.request))
        .map_err(|error| (error.kind.code(), error.message))
}

/// Status line, headers, blank line, body; JSON bodies pretty-printed. `raw`: body bytes only.
fn print_response(response: &Response, raw: bool) -> u8 {
    if raw {
        write_stdout(&response.body);
        return 0;
    }
    let mut head = format!("HTTP/1.1 {}\n", response.status);
    for (name, value) in &response.headers {
        let _ = writeln!(head, "{name}: {value}");
    }
    head.push('\n');
    let mut out = head.into_bytes();
    out.extend_from_slice(&display_body(response));
    if out.last() != Some(&b'\n') {
        out.push(b'\n');
    }
    write_stdout(&out);
    0
}

fn display_body(response: &Response) -> Vec<u8> {
    let is_json = response
        .header("content-type")
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("json"));
    if is_json
        && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&response.body)
        && let Ok(pretty) = serde_json::to_string_pretty(&value)
    {
        return pretty.into_bytes();
    }
    response.body.clone()
}

/// A closed pipe (`relay send … | head`) is the reader's choice, not an error.
fn write_stdout(bytes: &[u8]) {
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(bytes);
    let _ = stdout.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_without_existing_files_fall_back_to_the_whole_string() {
        assert_eq!(
            parse_target("missing.http:12"),
            (PathBuf::from("missing.http"), Selector::Line(12))
        );
        assert_eq!(
            parse_target("missing.http#login"),
            (PathBuf::from("missing.http#login"), Selector::Only)
        );
    }

    #[test]
    fn keys_select_by_name_position_or_report_candidates() {
        let parsed = parse_file(
            Path::new("api.http"),
            "### a\nGET http://h/1\n\n###\nGET http://h/2\n\n### a\nGET http://h/3\n",
        );

        let key = |k: &str| select(&parsed, &Selector::Key(k.to_owned())).map(|r| r.position);
        assert_eq!(key("a#2"), Ok(3));
        assert_eq!(key("#2"), Ok(2));
        assert_eq!(key("2"), Ok(2));
        assert_eq!(key("a").map_err(|e| e.0), Err("usage.ambiguous_request"));
        assert_eq!(key("b").map_err(|e| e.0), Err("usage.unknown_request"));
        assert_eq!(
            select(&parsed, &Selector::Line(5)).map(|r| r.position),
            Ok(2)
        );
    }
}
