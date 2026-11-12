use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::auth;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::span::Span;
use crate::syntax::{InPlaceVariable, ParsedFile};

use super::dynamic::{Dynamic, dynamic};
use super::expr::{self, Expr};
use super::render::render;
use super::template;
use super::{DynamicKey, ResolveContext, VariableSource};

pub(super) struct Found {
    pub value: String,
    pub source: VariableSource,
}

pub(super) enum Problem {
    /// Not defined (or unusable); the caller decides how bad that is.
    Missing(String),
    /// Always an error, wherever the reference occurs.
    Fatal(Diagnostic),
}

#[derive(Clone)]
enum InPlace {
    Visiting,
    Done(Result<String, Unresolved>),
}

/// Deeper chains of in-place variables are refused instead of overflowing the stack.
const MAX_DEPTH: usize = 64;

/// Why an in-place variable has no value. Unlike undefined names, these
/// poison every variable that refers to it instead of becoming empty.
#[derive(Clone)]
enum Unresolved {
    /// A cycle or a name defined more than once.
    Poisoned(String),
    TooDeep,
}

/// Variable lookup for one request; in-place values are evaluated lazily, once.
pub(super) struct Scope<'a> {
    ctx: &'a ResolveContext,
    definitions: HashMap<&'a str, Vec<&'a InPlaceVariable>>,
    evaluated: HashMap<String, InPlace>,
    depth: usize,
    pub warnings: Vec<Diagnostic>,
    /// Errors met while evaluating in-place values.
    pub errors: Vec<Diagnostic>,
    /// Every private value looked up, also inside in-place values, for masking.
    pub secrets: Vec<String>,
    /// Dynamic values produced or reused, by reference position ([`DynamicKey`]).
    pub drawn: BTreeMap<DynamicKey, String>,
    /// How many dynamic lookups each reference offset has had; tells apart references that
    /// share a span, such as all references in a file body.
    dynamic_seen: HashMap<usize, usize>,
}

impl<'a> Scope<'a> {
    pub fn new(file: &'a ParsedFile, ctx: &'a ResolveContext) -> Self {
        let mut definitions: HashMap<&str, Vec<&InPlaceVariable>> = HashMap::new();
        for var in &file.variables {
            definitions
                .entry(var.name.value.as_str())
                .or_default()
                .push(var);
        }
        Self {
            ctx,
            definitions,
            evaluated: HashMap::new(),
            depth: 0,
            warnings: Vec::new(),
            errors: Vec::new(),
            secrets: Vec::new(),
            drawn: BTreeMap::new(),
            dynamic_seen: HashMap::new(),
        }
    }

    /// Resolves `name` with the precedence observed in `ijhttp`: per-request variables
    /// (`request.variables.set`), in-place, globals, `-P`, private env, `-V`, public env, with
    /// the app's once values above all of them. The first source that defines the root name
    /// decides, even if the path below it is missing. `globals` is false inside in-place
    /// values, which see neither globals nor per-request variables.
    pub fn lookup(&mut self, name: &str, span: Span, globals: bool) -> Result<Found, Problem> {
        let found = self.find(name, span, globals)?;
        if found.source.is_secret() {
            self.secrets.push(found.value.clone());
        }
        Ok(found)
    }

    fn find(&mut self, name: &str, span: Span, globals: bool) -> Result<Found, Problem> {
        if name.starts_with("$auth.") {
            return self.auth(name, span);
        }
        if name.starts_with('$') && !name.starts_with("$.") {
            return self.dynamic(name, span);
        }
        let expr = expr::parse(name)
            .ok_or_else(|| Problem::Missing(format!("`{name}` is not a valid variable name")))?;
        let missing = || Problem::Missing(format!("variable `{name}` is not defined"));
        let (value, source) = self.root(&expr, span, globals)?.ok_or_else(missing)?;
        let value = expr::walk(&value, &expr.steps).ok_or_else(missing)?;
        if value.is_array() {
            return Err(fatal(
                DiagnosticKind::CollectionNotSupported,
                span,
                format!(
                    "`{name}` is a collection; iterating over collections is not supported yet"
                ),
            ));
        }
        Ok(Found {
            value: render(value),
            source,
        })
    }

    fn root(
        &mut self,
        expr: &Expr,
        span: Span,
        globals: bool,
    ) -> Result<Option<(Value, VariableSource)>, Problem> {
        let root = expr.root.as_str();
        if let Some(value) = self.ctx.once_values.get(root) {
            return Ok(Some((Value::String(value.clone()), VariableSource::Once)));
        }
        if let Some(value) = self.ctx.request_variables.get(root).filter(|_| globals) {
            return Ok(Some((value.clone(), VariableSource::Request)));
        }
        if let Some(defs) = self.definitions.get(root).cloned() {
            let value = self.in_place(root).map_err(|why| match why {
                Unresolved::Poisoned(message) => Problem::Missing(message),
                Unresolved::TooDeep => fatal(
                    DiagnosticKind::NestingTooDeep,
                    span,
                    format!("`{root}` nests in-place variables more than {MAX_DEPTH} levels deep"),
                ),
            })?;
            let span = defs[0].span;
            return Ok(Some((
                Value::String(value),
                VariableSource::InPlace { span },
            )));
        }
        Ok(self.layers(root, globals).into_iter().next())
    }

    /// Every source that defines the top-level name `root`, highest precedence first; the first
    /// one decides. Explanations list the rest as overridden.
    pub fn sources(&self, root: &str) -> Vec<VariableSource> {
        let once = self
            .ctx
            .once_values
            .contains_key(root)
            .then_some(VariableSource::Once);
        let request = self
            .ctx
            .request_variables
            .contains_key(root)
            .then_some(VariableSource::Request);
        let in_place = self
            .definitions
            .get(root)
            .map(|defs| VariableSource::InPlace { span: defs[0].span });
        once.into_iter()
            .chain(request)
            .chain(in_place)
            .chain(
                self.layers(root, true)
                    .into_iter()
                    .map(|(_, source)| source),
            )
            .collect()
    }

    /// The sources outside the file, in the precedence observed in `ijhttp`.
    fn layers(&self, root: &str, globals: bool) -> Vec<(Value, VariableSource)> {
        let ctx = self.ctx;
        let string = |s: &String| Value::String(s.clone());
        [
            globals
                .then(|| ctx.globals.get(root))
                .flatten()
                .map(|v| (v.clone(), VariableSource::Global)),
            ctx.cli_private_variables
                .get(root)
                .map(|v| (string(v), VariableSource::CliPrivate)),
            env_layer(&ctx.env.private, root),
            ctx.cli_variables
                .get(root)
                .map(|v| (string(v), VariableSource::Cli)),
            env_layer(&ctx.env.public, root),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn dynamic(&mut self, name: &str, span: Span) -> Result<Found, Problem> {
        let value = match dynamic(name) {
            Dynamic::Value(value) => self.pinned(span, value),
            Dynamic::Env(var) => return self.os_env(&var, span),
            Dynamic::Unsupported => {
                return Err(fatal(
                    DiagnosticKind::UnsupportedVariable,
                    span,
                    format!("dynamic variable `{name}` is not supported"),
                ));
            }
        };
        Ok(Found {
            value,
            source: VariableSource::Dynamic,
        })
    }

    /// The value an earlier pass drew for this reference (the pre-request view), so a handler
    /// that signs the substituted body signs what is sent; otherwise `fresh`.
    fn pinned(&mut self, span: Span, fresh: String) -> String {
        let seen = self.dynamic_seen.entry(span.start.offset).or_insert(0);
        let key = DynamicKey {
            offset: span.start.offset,
            nth: *seen,
        };
        *seen += 1;
        let value = self.ctx.pinned_dynamic.get(&key).cloned().unwrap_or(fresh);
        self.drawn.insert(key, value.clone());
        value
    }

    fn auth(&self, name: &str, span: Span) -> Result<Found, Problem> {
        let Some(reference) = auth::parse_reference(name) else {
            return Err(fatal(
                DiagnosticKind::UnsupportedVariable,
                span,
                format!("dynamic variable `{name}` is not supported"),
            ));
        };
        let id = reference.id;
        let Some(token) = self.ctx.auth_tokens.get(id) else {
            if !self.ctx.env.auth.iter().any(|config| config.id == id) {
                return Err(fatal(
                    DiagnosticKind::UnknownAuth,
                    span,
                    auth::unknown_message(id),
                ));
            }
            return Err(fatal(
                DiagnosticKind::AuthFailed,
                span,
                format!("no token was acquired for auth configuration `{id}`"),
            ));
        };
        let value = token.value(reference.kind).ok_or_else(|| {
            fatal(
                DiagnosticKind::AuthFailed,
                span,
                format!("the token response for `{id}` has no `id_token`"),
            )
        })?;
        Ok(Found {
            value: value.to_owned(),
            source: VariableSource::Auth { id: id.to_owned() },
        })
    }

    fn os_env(&self, var: &str, span: Span) -> Result<Found, Problem> {
        if !self.ctx.trust.allow_env.allows(var) {
            return Err(fatal(
                DiagnosticKind::EnvNotAllowed,
                span,
                format!("`$env.{var}` reads the environment; allow it with `--allow-env {var}`"),
            ));
        }
        let value = std::env::var(var)
            .map_err(|_| Problem::Missing(format!("environment variable `{var}` is not set")))?;
        Ok(Found {
            value,
            source: VariableSource::OsEnv,
        })
    }

    /// Value of an in-place variable. Its references see everything except
    /// globals; undefined ones become empty (as in `ijhttp`) with a warning.
    fn in_place(&mut self, name: &str) -> Result<String, Unresolved> {
        match self.evaluated.get(name) {
            Some(InPlace::Done(result)) => return result.clone(),
            Some(InPlace::Visiting) => {
                return Err(Unresolved::Poisoned(format!(
                    "variable `{name}` refers to itself"
                )));
            }
            None => {}
        }
        let defs = self.definitions.get(name).cloned().unwrap_or_default();
        let [def] = defs.as_slice() else {
            let message = format!("variable `{name}` is defined more than once");
            return Err(Unresolved::Poisoned(message));
        };
        if self.depth >= MAX_DEPTH {
            return Err(Unresolved::TooDeep);
        }
        self.evaluated.insert(name.to_owned(), InPlace::Visiting);
        self.depth += 1;
        let result = self.evaluate(def);
        self.depth -= 1;
        self.evaluated
            .insert(name.to_owned(), InPlace::Done(result.clone()));
        result
    }

    fn evaluate(&mut self, def: &InPlaceVariable) -> Result<String, Unresolved> {
        let text = def.value.value.as_str();
        let occurrences = template::scan(text);
        let refs: Vec<_> = def.variables.iter().collect();
        let spans = template::spans(&occurrences, &refs, def.value.span);
        let mut values = Vec::with_capacity(occurrences.len());
        for (occ, span) in occurrences.iter().zip(spans) {
            if let Some(poison) = self.poison_through(&occ.name) {
                return Err(poison);
            }
            match self.lookup(&occ.name, span, false) {
                Ok(found) => values.push(found.value),
                Err(Problem::Missing(msg)) => {
                    self.warn(
                        span,
                        format!("{msg}; `{}` uses an empty value", def.name.value),
                    );
                    values.push(String::new());
                }
                Err(Problem::Fatal(diagnostic)) => {
                    self.errors.push(diagnostic);
                    values.push(String::new());
                }
            }
        }
        Ok(template::substitute(text, &occurrences, |idx| {
            values.get(idx).cloned()
        }))
    }

    /// Why `name` cannot be used, if it is an in-place variable that has no value.
    fn poison_through(&mut self, name: &str) -> Option<Unresolved> {
        let root = expr::parse(name)?.root;
        if !self.definitions.contains_key(root.as_str()) {
            return None;
        }
        self.in_place(&root).err()
    }

    fn warn(&mut self, span: Span, message: String) {
        self.warnings.push(Diagnostic::warning(
            DiagnosticKind::MissingVariable,
            span,
            message,
        ));
    }
}

fn env_layer(
    layer: &std::collections::BTreeMap<String, crate::env::EnvVariable>,
    root: &str,
) -> Option<(Value, VariableSource)> {
    layer
        .get(root)
        .map(|var| (var.value.clone(), VariableSource::Env(var.source.clone())))
}

pub(super) fn fatal(kind: DiagnosticKind, span: Span, message: String) -> Problem {
    Problem::Fatal(Diagnostic::error(kind, span, message))
}
