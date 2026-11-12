//! Variable explanation for unsaved editor text, in the context a Send of that text would use.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::{RunError, RunOptions};
use crate::resolve::{Explanation, explain, explain_environment};
use crate::syntax::parse_file;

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
    Ok(explain(&parse_file(path, text), &ctx, offset))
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
