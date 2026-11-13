//! Pre-request handlers (`< {% %}`, `< file.js`): run before the request is resolved, after the
//! parse check and before the OAuth pre-pass, so values they set also reach auth
//! configurations.
//!
//! # Semantics observed in `ijhttp` 2025.2
//!
//! Probed on 2026-11-12 against the echo server; the handler wrote what it saw into a
//! variable that the request then sent. The API itself is the one in `ijhttp`'s bundled
//! `js-graalvm-pre-script-handler.js`.
//!
//! - `request.variables.set(name, value)` is visible to `{{name}}` in this request only (the
//!   next request sent `{{pv}}` literally) and wins over every other source, in-place
//!   variables included (`both=per-request` over `@both` and the environment). In-place values
//!   do not see it (`@x = [{{pv}}]` sent `[]`). Values render like environment values: `42`,
//!   `true`, `null`, `1.50` as `1.5`, objects pretty-printed.
//! - `request.variables.get(name)` returns only what a pre-request handler of this request set,
//!   `undefined` otherwise (also for environment names). The request's response handlers read
//!   the same values, but `null` for unknown names (rules in `script/mod.rs`).
//! - `client.global.set` in a pre-request handler is visible to the same request and to later
//!   ones.
//! - `request.url.getRaw()` is the URL as written with `http://` added when the scheme is
//!   missing (`http://{{host}}/x`); `tryGetSubstituted()` replaces what is known before the
//!   handler runs (environment, in-place, globals, dynamic variables) and keeps the rest as
//!   written. Neither is percent-encoded. Variables the handler sets do not show up there.
//! - `request.body.getRaw()` and `tryGetSubstituted()` are `null` without a body; `< file`
//!   parts are included (raw: the file text unsubstituted).
//! - `request.headers.all()` lists the request's own headers (not `client.global.headers`),
//!   with `name`, `getRawValue()` and `tryGetSubstitutedValue()`; `findByName` ignores case
//!   and returns `null` for a missing header.
//! - A dynamic variable has the same value in `tryGetSubstituted()` and in the sent request
//!   (`{{$uuid}}`, `{{$timestamp}}`), so a handler can sign the substituted body.
//! - `client` has only `global` and `log`; `client.test`, `client.assert`, `client.exit` and
//!   `response` are undefined. `crypto` offers `sha1`, `sha256`, `sha384`, `sha512`, `md5`,
//!   `hmac.*` (text, hex or Base64 secret) and `randomUUID`; digests print as lowercase hex or
//!   Base64 (URL-safe without padding on request). A builder starts over after `digest()`.
//! - `# @no-redirect` and the other directives keep working on a request with a handler.
//! - Two pre-request handlers in one block make `ijhttp` skip the request without a message.
//!
//! # Deliberate differences
//!
//! - `ijhttp` runs a pre-request handler twice per request (a counter in a global went up by
//!   two), the first time apparently for the request line it prints; the second run sees the
//!   first run's variables in `tryGetSubstituted()`. relay runs it once.
//! - An exception in a pre-request handler stops the whole `ijhttp` run with exit code 1 and
//!   no report. relay fails only that request (`script.exception`, exit code 1 like a failing
//!   response handler, the request is not sent) and runs the next one; globals and
//!   `client.global.headers` the failing handler set are discarded, as if the run had stopped
//!   there. (A failing response handler keeps its global headers, as in `ijhttp`.)
//! - relay runs several pre-request handlers of one block in order, sharing
//!   `request.variables`, and warns (`parse.multiple_pre_request_handlers`).
//! - `crypto.subtle`, `request.iteration()` and `request.templateValue()` raise
//!   `script.unsupported_api`.
//! - `client.log` output, which `ijhttp` does not print, goes into the request's result
//!   (`RequestResult::logs`), also when the handler fails.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::handlers::{load_sources, script_error};
use crate::report::ResultError;
use crate::resolve::{Masker, ResolveContext, view};
use crate::script::{Globals, HandlerOrigin, Limits, PreRequestInput, run_pre_request_handler};
use crate::syntax::{ParsedFile, Request};

/// What pre-request handlers read and change besides the request's own variables.
pub(super) struct Shared<'a> {
    pub globals: &'a mut BTreeMap<String, Value>,
    pub global_headers: &'a mut Vec<(String, String)>,
    pub environment: &'a BTreeMap<String, Value>,
    /// `client.log` and `console.log` lines, kept also when a handler fails.
    pub logs: &'a mut Vec<String>,
}

/// Runs the request's pre-request handlers in order and returns the context to resolve the
/// request with: their `request.variables`, the globals after them and the dynamic values
/// they saw. Without handlers, `ctx` unchanged.
///
/// # Errors
///
/// A handler file that is missing or outside the workspace, or the first handler that fails;
/// the request must not be sent.
pub(super) fn apply(
    parsed: &ParsedFile,
    request: &Request,
    ctx: &ResolveContext,
    workspace_root: &Path,
    shared: &mut Shared<'_>,
) -> Result<ResolveContext, ResultError> {
    let mut ctx = ctx.clone();
    if request.pre_request_handlers.is_empty() {
        return Ok(ctx);
    }
    let sources = load_sources(
        parsed,
        &request.pre_request_handlers,
        &ctx.trust,
        workspace_root,
    )?;
    ctx.globals.clone_from(shared.globals);
    let seen = view(parsed, request, &ctx);
    let mut variables = Globals::new();
    for source in &sources {
        let input = PreRequestInput {
            request: &seen,
            globals: shared.globals,
            global_headers: shared.global_headers,
            environment: shared.environment,
            variables: &variables,
            origin: HandlerOrigin {
                path: &source.path,
                first_line: source.first_line,
            },
            limits: Limits::default(),
        };
        let outcome = run_pre_request_handler(&source.code, &input);
        shared.logs.extend(outcome.logs);
        if let Some(error) = &outcome.error {
            return Err(script_error(source, error, "pre-request handler: "));
        }
        *shared.global_headers = outcome.global_headers;
        *shared.globals = outcome.globals;
        variables = outcome.variables;
    }
    ctx.globals.clone_from(shared.globals);
    ctx.request_variables = variables;
    ctx.pinned_dynamic = seen.dynamic;
    Ok(ctx)
}

/// Masks every value from a secret source: in an error raised before the request was resolved,
/// and in handler logs, which can print private values the request itself does not use.
pub(super) fn secret_masker(ctx: &ResolveContext) -> Masker {
    Masker::new(&secret_values(ctx))
}

/// Every value a handler can read from a secret source (private env values, `-P`, once
/// values). A handler can copy one into `request.variables` or a global, where the resolver no
/// longer sees it as secret.
pub(super) fn secret_values(ctx: &ResolveContext) -> Vec<String> {
    let mut values = Vec::new();
    for var in ctx.env.private.values() {
        collect_secret(&var.value, &mut values);
    }
    values.extend(ctx.cli_private_variables.values().cloned());
    values.extend(ctx.once_values.values().cloned());
    values
}

/// The value as a handler can print it, and for an object or array every value inside it as
/// well: `request.environment.get("credentials").token` is a string of its own.
fn collect_secret(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(_) | Value::Object(_) => {
            out.push(value.to_string());
            collect_strings(value, out);
        }
        other => out.push(other.to_string()),
    }
}

/// Only the strings inside a container: a number or a flag in there would mask every `true` and
/// `12345` in the output.
fn collect_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                collect_strings(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_strings(item, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::collect_secret;

    #[test]
    fn only_strings_inside_a_container_become_needles() {
        let value = json!({"port": 12345, "debug": true, "none": null, "token": "s3cr3t-nested", "list": ["alpha-secret", 7]});
        let mut needles = Vec::new();

        collect_secret(&value, &mut needles);

        for secret in ["s3cr3t-nested", "alpha-secret"] {
            assert!(needles.contains(&secret.to_owned()), "{secret}");
        }
        // A number or a flag inside the object would mask every `true` and `12345` in the output.
        for plain in ["12345", "true", "null", "7"] {
            assert!(!needles.contains(&plain.to_owned()), "{plain}");
        }
    }

    #[test]
    fn a_value_that_is_not_a_container_is_kept_as_it_prints() {
        let mut needles = Vec::new();
        collect_secret(&json!(482_913), &mut needles);
        assert_eq!(needles, ["482913"]);
    }
}
