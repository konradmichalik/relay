//! Variable explanation for unsaved editor text, in the context a Send of that text would use.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::handlers::load_sources;
use super::{RunError, RunOptions};
use crate::resolve::{Explanation, ResolveContext, explain, explain_environment, preview_url};
use crate::script::{Assigned, assigned_names};
use crate::syntax::{ParsedFile, parse_file};

/// Explains the `{{…}}` at byte `offset` of `text`, read as the content of `path`, with the env
/// files, environment and trust of `options` and the session's `globals`
/// ([`super::RunSession::globals`]). `Ok(None)` when `offset` is not inside a reference.
///
/// # Errors
///
/// An env file problem or an unknown environment, as when sending.
pub fn explain_variable(
    options: &RunOptions,
    globals: &BTreeMap<String, Value>,
    path: &Path,
    text: &str,
    offset: usize,
) -> Result<Option<Explanation>, RunError> {
    let mut ctx = options.context(path)?;
    ctx.globals.clone_from(globals);
    let parsed = parse_file(path, text);
    let assigned = handler_names(&parsed, &ctx, offset);
    Ok(explain(&parsed, &ctx, offset).map(|info| info.with_handler_names(&assigned)))
}

/// What the pre-request handlers of the request around `offset` set, read from their text.
/// Handler files that cannot be read are skipped; sending reports them.
fn handler_names(parsed: &ParsedFile, ctx: &ResolveContext, offset: usize) -> Assigned {
    let Some(request) = parsed
        .requests
        .iter()
        .find(|r| r.span.start.offset <= offset && offset <= r.span.end.offset)
    else {
        return Assigned::default();
    };
    load_sources(
        parsed,
        &request.pre_request_handlers,
        &ctx.trust,
        &ctx.trust.workspace_root,
    )
    .unwrap_or_default()
    .iter()
    .map(|source| assigned_names(&source.code))
    .fold(Assigned::default(), |all, one| Assigned {
        globals: [all.globals, one.globals].concat(),
        request_variables: [all.request_variables, one.request_variables].concat(),
        computed_request_variable: all.computed_request_variable || one.computed_request_variable,
    })
}

/// The variables of the selected environment as a Send from `path` would see them: env files
/// found from its folder and the session's `globals`, but nothing defined in the file itself.
/// The command palette lists names that have no reference in any text.
///
/// # Errors
///
/// An env file problem or an unknown environment, as when sending.
pub fn list_variables(
    options: &RunOptions,
    globals: &BTreeMap<String, Value>,
    path: &Path,
) -> Result<Vec<Explanation>, RunError> {
    let mut ctx = options.context(path)?;
    ctx.globals.clone_from(globals);
    Ok(explain_environment(&parse_file(path, ""), &ctx))
}

/// Method and URL of one request, as [`request_targets`] resolves them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestTarget {
    /// 1-based position, the outline's `index`.
    pub index: usize,
    /// The outline's `key` (`name`, `name#2`, `#3`).
    pub key: String,
    /// Upper case.
    pub method: String,
    /// See [`preview_url`]: unresolved references stay as written, private values may be in it.
    pub url: String,
}

/// The URL of every request of `text` (read as the content of `path`) resolved with the env
/// files, environment and trust of `options` and the session's `globals`, without sending; for
/// matching requests to spec operations.
///
/// # Errors
///
/// An env file problem or an unknown environment, as when sending.
pub fn request_targets(
    options: &RunOptions,
    globals: &BTreeMap<String, Value>,
    path: &Path,
    text: &str,
) -> Result<Vec<RequestTarget>, RunError> {
    let mut ctx = options.context(path)?;
    ctx.globals.clone_from(globals);
    let parsed = parse_file(path, text);
    Ok(parsed
        .requests
        .iter()
        .map(|request| RequestTarget {
            index: request.position,
            key: request.key.clone(),
            method: request.method.value.to_ascii_uppercase(),
            url: preview_url(&parsed, request, &ctx).trim().to_owned(),
        })
        .collect())
}
