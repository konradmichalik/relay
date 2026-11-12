//! What a `{{name}}` in the editor resolves to (concept §6.3, hover and ⌘I): the value as the
//! resolver would substitute it, the source that wins and the lower ones it overrides. The
//! lookup is the resolver's own ([`Scope`]), so precedence cannot drift.

use std::collections::BTreeSet;

use crate::auth;
use crate::diagnostic::DiagnosticKind;
use crate::script::Assigned;
use crate::span::{Position, Span};
use crate::syntax::{ParsedFile, VariableRef};

use super::dynamic::{Dynamic, dynamic};
use super::expr;
use super::render::render;
use super::scope::{Problem, Scope};
use super::{MASK, Masker, ResolveContext, VariableSource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explanation {
    /// The reference as written between the braces, trimmed.
    pub name: String,
    /// `None` when missing or not known before sending (dynamic variables, tokens, blocked
    /// `$env`). Values from secret sources are [`MASK`], private values inside others masked.
    pub value: Option<String>,
    pub masked: bool,
    /// The source that decides; `None` when nothing defines the name.
    pub source: Option<VariableSource>,
    /// Lower-precedence sources that also define the top-level name, highest first.
    pub overrides: Vec<VariableSource>,
    /// `$env.NAME` that the workspace's trust does not allow.
    pub blocked_by_trust: bool,
}

impl Explanation {
    /// Adds the names the request's pre-request handlers set, read from their text without
    /// running them ([`crate::script::assigned_names`]), as [`VariableSource::Request`]: a
    /// `request.variables.set` name above in-place variables, a `client.global.set` name below
    /// them and above every other source. When a handler decides, the value is unknown before
    /// sending.
    #[must_use]
    pub fn with_handler_names(self, assigned: &Assigned) -> Self {
        if self.name.starts_with('$') && !self.name.starts_with("$.") {
            return self;
        }
        let Some(root) = expr::parse(&self.name).map(|expr| expr.root) else {
            return self;
        };
        let sets = |names: &[String]| names.contains(&root);
        let sources: Vec<VariableSource> =
            self.source.iter().chain(&self.overrides).cloned().collect();
        let at = if sets(&assigned.request_variables) {
            sources
                .iter()
                .take_while(|s| matches!(s, VariableSource::Once))
                .count()
        } else if sets(&assigned.globals) {
            sources
                .iter()
                .take_while(|s| {
                    matches!(
                        s,
                        VariableSource::Once
                            | VariableSource::Request
                            | VariableSource::InPlace { .. }
                    )
                })
                .count()
        } else {
            return self;
        };
        if sources.contains(&VariableSource::Request) {
            return self;
        }
        let mut ordered = sources;
        ordered.insert(at, VariableSource::Request);
        let decided = at == 0;
        let mut ordered = ordered.into_iter();
        Self {
            source: ordered.next(),
            overrides: ordered.collect(),
            value: if decided { None } else { self.value },
            masked: !decided && self.masked,
            blocked_by_trust: !decided && self.blocked_by_trust,
            name: self.name,
        }
    }
}

/// Explains the reference of `file` that contains `offset` (its braces included, or right
/// after them); `None` when `offset` is not inside a reference.
#[must_use]
pub fn explain(file: &ParsedFile, ctx: &ResolveContext, offset: usize) -> Option<Explanation> {
    let reference = file
        .variable_refs()
        .find(|r| r.span.start.offset <= offset && offset <= r.span.end.offset)?;
    Some(explain_ref(file, ctx, reference))
}

/// Every top-level name of the selected environment (public and private file), sorted, each
/// explained as if `{{name}}` were written in `file`. Empty without a selected environment.
#[must_use]
pub fn explain_environment(file: &ParsedFile, ctx: &ResolveContext) -> Vec<Explanation> {
    let names: BTreeSet<&String> = ctx
        .env
        .public
        .keys()
        .chain(ctx.env.private.keys())
        .collect();
    explain_names(file, ctx, names.into_iter().cloned())
}

/// Each of `names` explained as if `{{name}}` were written in `file`, in the given order.
pub fn explain_names(
    file: &ParsedFile,
    ctx: &ResolveContext,
    names: impl IntoIterator<Item = String>,
) -> Vec<Explanation> {
    names
        .into_iter()
        .map(|name| explain_name(file, ctx, name, no_span()))
        .collect()
}

/// The unmasked value `{{name}}` in `file` resolves to, for an explicit reveal of that one
/// value; `None` when nothing defines it and for `$` names (dynamic, `$env`, tokens).
#[must_use]
pub fn reveal(file: &ParsedFile, ctx: &ResolveContext, name: &str) -> Option<String> {
    if name.starts_with('$') && !name.starts_with("$.") {
        return None;
    }
    Scope::new(file, ctx)
        .lookup(name, no_span(), true)
        .ok()
        .map(|found| found.value)
}

/// There is no reference in the text; the span would only label diagnostics, none are shown.
fn no_span() -> Span {
    let start = Position {
        offset: 0,
        line: 1,
        column: 1,
    };
    Span { start, end: start }
}

fn explain_ref(file: &ParsedFile, ctx: &ResolveContext, reference: &VariableRef) -> Explanation {
    explain_name(file, ctx, reference.name.trim().to_owned(), reference.span)
}

fn explain_name(file: &ParsedFile, ctx: &ResolveContext, name: String, span: Span) -> Explanation {
    let mut scope = Scope::new(file, ctx);
    let mut sources = candidates(&scope, &name).into_iter();
    let found = scope.lookup(&name, span, true);
    let source = sources.next();
    let mut info = Explanation {
        name,
        value: None,
        masked: false,
        source,
        overrides: sources.collect(),
        blocked_by_trust: false,
    };
    match found {
        Ok(found)
            if !matches!(
                found.source,
                VariableSource::Dynamic | VariableSource::Auth { .. }
            ) =>
        {
            let shown = shown_value(&found.value, &found.source, ctx, &scope.secrets);
            info.masked = shown != found.value;
            info.value = Some(shown);
        }
        Err(Problem::Fatal(diagnostic)) if diagnostic.kind == DiagnosticKind::EnvNotAllowed => {
            info.blocked_by_trust = true;
        }
        Ok(_) | Err(_) => {}
    }
    info
}

/// The sources that define `name`, highest first, without looking values up.
fn candidates(scope: &Scope<'_>, name: &str) -> Vec<VariableSource> {
    if name.starts_with("$auth.") {
        return auth::parse_reference(name)
            .map(|reference| VariableSource::Auth {
                id: reference.id.to_owned(),
            })
            .into_iter()
            .collect();
    }
    if name.starts_with('$') && !name.starts_with("$.") {
        return match dynamic(name) {
            Dynamic::Value(_) => vec![VariableSource::Dynamic],
            Dynamic::Env(_) => vec![VariableSource::OsEnv],
            Dynamic::Unsupported => Vec::new(),
        };
    }
    expr::parse(name)
        .map(|expr| scope.sources(&expr.root))
        .unwrap_or_default()
}

/// Secret sources show only the mask. A global may hold a copy of a private value, so a value
/// equal to one is masked whole; private values inside other values are masked like in reports.
fn shown_value(
    value: &str,
    source: &VariableSource,
    ctx: &ResolveContext,
    secrets: &[String],
) -> String {
    let private: Vec<String> = ctx
        .env
        .private
        .values()
        .map(|var| render(&var.value))
        .chain(ctx.cli_private_variables.values().cloned())
        .chain(ctx.once_values.values().cloned())
        .chain(secrets.iter().cloned())
        .collect();
    let equals_private = !value.is_empty() && private.iter().any(|secret| secret == value);
    if source.is_secret() || equals_private {
        return MASK.to_owned();
    }
    Masker::new(&private).apply(value)
}
