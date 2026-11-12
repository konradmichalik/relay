//! Variable explanation for unsaved editor text, in the context a Send of that text would use.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::handlers::load_sources;
use super::{RunError, RunOptions};
use crate::resolve::{
    Explanation, ResolveContext, explain, explain_environment, explain_names, parse_root,
    preview_url, reveal,
};
use crate::script::{Assigned, assigned_names};
use crate::syntax::{ParsedFile, Request, parse_file};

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
fn handler_names(parsed: &ParsedFile, ctx: &ResolveContext, offset: usize) -> Assigned {
    let around = parsed
        .requests
        .iter()
        .filter(|r| r.span.start.offset <= offset && offset <= r.span.end.offset)
        .take(1);
    assigned_by(parsed, ctx, around)
}

/// What the pre-request handlers of `requests` set, read from their text. Handler files that
/// cannot be read are skipped; sending reports them.
fn assigned_by<'a>(
    parsed: &ParsedFile,
    ctx: &ResolveContext,
    requests: impl Iterator<Item = &'a Request>,
) -> Assigned {
    requests
        .flat_map(|request| {
            load_sources(
                parsed,
                &request.pre_request_handlers,
                &ctx.trust,
                &ctx.trust.workspace_root,
            )
            .unwrap_or_default()
        })
        .map(|source| assigned_names(&source.code))
        .fold(Assigned::default(), |all, one| Assigned {
            globals: [all.globals, one.globals].concat(),
            request_variables: [all.request_variables, one.request_variables].concat(),
            computed_request_variable: all.computed_request_variable
                || one.computed_request_variable,
        })
}

/// One name of [`variable_overview`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewEntry {
    pub explanation: Explanation,
    /// The text references the name (`{{name}}` or a path below it, such as `{{name.id}}`).
    pub used: bool,
}

/// Every top-level name a send from `path` with the unsaved `text` could see, sorted: the
/// selected environment's public and private values, the in-place variables of `text`, the
/// session's `globals`, the literal names the file's pre-request handlers set, and the names
/// `text` references without a definition (`source: None`). `$` names (dynamic, `$env`,
/// tokens) are left out. A name a handler sets is placed as for a request whose handler sets
/// it ([`Explanation::with_handler_names`]).
///
/// # Errors
///
/// An env file problem or an unknown environment, as when sending.
pub fn variable_overview(
    options: &RunOptions,
    globals: &BTreeMap<String, Value>,
    path: &Path,
    text: &str,
) -> Result<Vec<OverviewEntry>, RunError> {
    let mut ctx = options.context(path)?;
    ctx.globals.clone_from(globals);
    let parsed = parse_file(path, text);
    let assigned = assigned_by(&parsed, &ctx, parsed.requests.iter());
    let used: BTreeSet<String> = parsed
        .variable_refs()
        .map(|r| r.name.trim())
        .filter(|name| !name.starts_with('$') || name.starts_with("$."))
        .filter_map(parse_root)
        .collect();
    let names: BTreeSet<String> = ctx
        .env
        .public
        .keys()
        .chain(ctx.env.private.keys())
        .chain(ctx.globals.keys())
        .cloned()
        .chain(parsed.variables.iter().map(|v| v.name.value.clone()))
        .chain(assigned.globals.iter().cloned())
        .chain(assigned.request_variables.iter().cloned())
        .chain(used.iter().cloned())
        .collect();
    Ok(explain_names(&parsed, &ctx, names)
        .into_iter()
        .map(|info| OverviewEntry {
            used: used.contains(&info.name),
            explanation: info.with_handler_names(&assigned),
        })
        .collect())
}

/// The unmasked value of `name` as a send from `path` with `text` would substitute it, for an
/// explicit reveal of one value ([`reveal`]). Callers must not log it.
///
/// # Errors
///
/// An env file problem or an unknown environment, as when sending.
pub fn reveal_variable(
    options: &RunOptions,
    globals: &BTreeMap<String, Value>,
    path: &Path,
    text: &str,
    name: &str,
) -> Result<Option<String>, RunError> {
    let mut ctx = options.context(path)?;
    ctx.globals.clone_from(globals);
    Ok(reveal(&parse_file(path, text), &ctx, name))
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
