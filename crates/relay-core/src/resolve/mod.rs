//! Turns a parsed [`Request`](crate::syntax::Request) into a [`ResolvedRequest`]: variables
//! substituted, file bodies read, the URL made absolute and encoded.
//!
//! # Rules observed with `ijhttp` 2025.2
//!
//! Probed on 2026-11-10 against the echo server and a raw socket listener
//! that logs the request line. Each rule names its probe.
//!
//! **Precedence**, highest first: per-request variables of pre-request
//! handlers (`request.variables.set`, probed 2026-11-12, see
//! `runner/pre_request.rs`), in-place variables, globals
//! (`client.global`), `-P`, private env file, `-V`, public env file. The
//! documented order (environment > global > in-place) is wrong. Probe: one
//! name per pair of sources, printed in the query of a request sent after a
//! handler had set the globals (`a=Q` private over public, `b=I` in-place
//! over env, `d=I` in-place over global, `e=G` global over public, `m=G`
//! global over private, `h=G` global over `-V`, `-V a` lost to private,
//! `-P c` won over private, `-V f` won over public).
//!
//! **Root names decide.** The first source that defines the top-level name
//! wins and a missing path below it is not looked up further down: private
//! `api: {sec}` hides public `api: {base}`, `{{api.base}}` stays unresolved.
//!
//! **`$shared`** is not supported: `{{i}}` defined only under `$shared` in
//! both files stayed unresolved.
//!
//! **In-place variables** are file-wide: a definition in a later block
//! serves an earlier request. Their references are resolved without globals
//! (`@x = {{gl}}` with global `gl` set gave an empty value, `@m2 = {{m}}`
//! took the private value although a global `m` existed), and undefined
//! references become empty. A name defined twice, or a cycle, leaves the
//! reference unresolved. relay warns (`resolve.missing_variable`, warning)
//! for the empty case and reports an error for the others.
//!
//! **Missing variables** are sent literally by `ijhttp` (`{{nope}}` arrived
//! as `%7B%7Bnope%7D%7D`). relay reports `resolve.missing_variable` instead,
//! except in file bodies, where `{{…}}` can be legitimate content and
//! `ijhttp`'s behaviour is kept.
//!
//! **JSON values**: names are `JSONPath` (`a.b`, `a['x.y']`, `a["x.y"]`,
//! `a[1]`, optional `$.` prefix). Numbers are normalised (`1.50` → `1.5`),
//! objects are printed by Jackson's pretty printer
//! (`{\n  "y" : "deep"\n}`, `[ 1, 2 ]`, `{ }`), and a reference that yields an
//! array makes `ijhttp` send one request per element; relay reports
//! `resolve.collection_not_supported`.
//!
//! **Dynamic variables** produce a fresh value per occurrence;
//! `$isoTimestamp` is UTC with microseconds. `$randomInt` was 42 in every
//! probe run; relay draws from `0..1000` as documented.
//!
//! **Scheme**: a URL not starting with `http://` or `https://` (case
//! sensitive) gets `http://` prepended after one leading `/` is dropped
//! (`localhost:8797/x` → `http://localhost:8797/x`, `/onlypath` →
//! `http://onlypath`). A path-only URL with a `Host` header uses that host.
//!
//! **Default encoding** (probe: one request per character in path and query,
//! raw listener). Path: only space becomes `%20`; `" < > \ ^ { | } [ ]`, the
//! backtick, control
//! characters and a `%` without two hex digits fail the request; everything
//! else is sent as written. Query: split at `&`, empty pairs dropped, each key
//! and value percent-decoded (an invalid escape fails the request) and
//! re-encoded like `java.net.URLEncoder` (`A-Za-z0-9.-*_` kept, space → `+`,
//! the rest `%XX`, so `+` → `%2B`, `%20` → `+`, `~` → `%7E`); `k=` becomes
//! `k`; a `#` after `?` is part of the query (`%23`); a trailing `?` is dropped.
//!
//! **`# @no-auto-encoding`**: path and query are sent as written, a
//! `#fragment` is dropped. Space, `" < > \ ^ { | }`, the backtick, invalid
//! escapes and, in the
//! path, `[]` fail the request.
//!
//! **Bodies**: parts are joined without separators (`before {{v}}`, `<
//! file`, `after` gave `before VALraw VAL textafter`); trailing blank lines
//! are dropped. File bodies get variables substituted whatever the content
//! type, dynamic ones included; undefined names stay literal; a missing file
//! fails the request.
//!
//! # Deliberate differences
//!
//! - Non-ASCII is percent-encoded as UTF-8 in path and query, also with
//!   `@no-auto-encoding`. `ijhttp` sends raw UTF-8 bytes in the path, which
//!   hyper's request target does not accept.
//! - Non-UTF-8 file bodies are sent unchanged. `ijhttp` decodes them as text,
//!   which replaces invalid bytes with U+FFFD.
//! - `ijhttp` moves some query pairs into a form body when the query has
//!   empty pairs (`?a=1&&b=2`) or the path contains `#`, and drops the query
//!   of `http://host?a=1`. relay keeps such queries in the URL.
//! - Dynamic variables relay does not support stay literal in file bodies,
//!   like undefined names (not probed with `ijhttp`).
//! - In-place variables nested more than 64 levels deep fail with
//!   `resolve.nesting_too_deep` instead of exhausting the stack.
//! - Variables in header names and multipart parts are not handled yet (M1).
//!
//! # Pre-request view
//!
//! [`view`] gives a pre-request handler the request as written and with what
//! is known before it runs substituted ([`ResolveContext::request_variables`]
//! are applied only afterwards). The dynamic values it draws are passed back
//! as [`ResolveContext::pinned_dynamic`], so the sent request carries the
//! same `{{$uuid}}` or `{{$timestamp}}` the handler may have signed, as in
//! `ijhttp`.
//!
//! # OAuth 2.0
//!
//! `{{$auth.token("id")}}` and `{{$auth.idToken("id")}}` read tokens that
//! [`crate::auth::TokenCache::prepare`] put into
//! [`ResolveContext::auth_tokens`] before the request is resolved; resolving
//! stays synchronous. Tokens are secret values. A token that was not acquired
//! fails with `resolve.auth_failed`, an id without configuration with
//! `resolve.unknown_auth`.

mod body;
mod dynamic;
mod explain;
mod expr;
mod mask;
mod render;
mod request;
mod scope;
mod template;
mod url;
mod view;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;

use crate::auth::AuthToken;
use crate::diagnostic::Diagnostic;
use crate::env::{EnvSet, ValueSource};
use crate::exchange::{RequestOptions, ResolvedRequest};
use crate::span::Span;

pub use explain::{Explanation, explain, explain_environment, explain_names, reveal};
pub(crate) use expr::parse_root;
pub use mask::{MASK, Masker};
use request::{Missing, Resolver};
pub use request::{preview_url, resolve, resolve_text};
pub(crate) use url::{finalize as finalize_url, form_encode};
pub use view::{HeaderView, RequestView, view};

/// Everything outside the file that variables can come from.
#[derive(Debug, Clone)]
pub struct ResolveContext {
    pub env: EnvSet,
    /// `client.global` values; strings set by scripts are `Value::String`.
    pub globals: BTreeMap<String, Value>,
    /// `-V name=value`.
    pub cli_variables: BTreeMap<String, String>,
    /// `-P name=value`.
    pub cli_private_variables: BTreeMap<String, String>,
    /// Values given for one send only (the app's missing-variable prompt); they win over every
    /// other source, in-place variables included, and are secret.
    pub once_values: BTreeMap<String, String>,
    pub trust: Trust,
    /// Tokens for `$auth.token`/`$auth.idToken` by auth id, filled by
    /// [`crate::auth::TokenCache::prepare`].
    pub auth_tokens: BTreeMap<String, AuthToken>,
    /// `request.variables.set` values of the request's pre-request handlers; above in-place
    /// variables, below once values.
    pub request_variables: BTreeMap<String, Value>,
    /// Dynamic values to reuse instead of drawing new ones, from [`RequestView::dynamic`].
    pub pinned_dynamic: BTreeMap<DynamicKey, String>,
    /// Network settings of the run; the request's directives override them.
    pub request_defaults: RequestOptions,
}

/// One `{{$…}}` lookup: the byte offset of its reference and how many dynamic lookups that
/// offset had before (references in file bodies share the span of the `< file` line).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DynamicKey {
    pub offset: usize,
    pub nth: usize,
}

impl ResolveContext {
    /// No environment, no globals, nothing trusted beyond `workspace_root`.
    #[must_use]
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            env: EnvSet::default(),
            globals: BTreeMap::new(),
            cli_variables: BTreeMap::new(),
            cli_private_variables: BTreeMap::new(),
            once_values: BTreeMap::new(),
            trust: Trust {
                workspace_root,
                allow_env: AllowEnv::None,
                allow_outside_workspace: false,
            },
            auth_tokens: BTreeMap::new(),
            request_variables: BTreeMap::new(),
            pinned_dynamic: BTreeMap::new(),
            request_defaults: RequestOptions::default(),
        }
    }
}

/// Workspace trust (concept §12.1, D12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    pub workspace_root: PathBuf,
    pub allow_env: AllowEnv,
    pub allow_outside_workspace: bool,
}

/// Which `$env.NAME` variables may be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllowEnv {
    None,
    All,
    Names(BTreeSet<String>),
}

impl AllowEnv {
    #[must_use]
    pub fn allows(&self, name: &str) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Names(names) => names.contains(name),
        }
    }
}

/// A resolved request plus where each substituted value came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub request: ResolvedRequest,
    /// One entry per `{{…}}` reference, in source order.
    pub variables: Vec<ResolvedVariable>,
    pub warnings: Vec<Diagnostic>,
    /// Values from secret sources ([`VariableSource::is_secret`]), including those
    /// substituted inside in-place variables; input for [`Masker`].
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedVariable {
    /// The reference as written between the braces, trimmed.
    pub name: String,
    pub value: String,
    pub source: VariableSource,
    /// The reference including its braces.
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariableSource {
    /// An `@name = value` line; `span` covers the definition.
    InPlace {
        span: Span,
    },
    Global,
    Cli,
    CliPrivate,
    /// A value given for one send only ([`ResolveContext::once_values`]).
    Once,
    Env(ValueSource),
    Dynamic,
    OsEnv,
    /// A token from the auth configuration `id` (`$auth.token`, `$auth.idToken`).
    Auth {
        id: String,
    },
    /// Set by a pre-request handler with `request.variables.set`; in an [`Explanation`], also a
    /// `client.global.set` of the request's own handlers
    /// ([`Explanation::with_handler_names`]).
    Request,
}

impl VariableSource {
    /// Values that outputs must mask: private env values, `-P`, once values, `$env.*` and
    /// tokens.
    #[must_use]
    pub fn is_secret(&self) -> bool {
        match self {
            Self::CliPrivate | Self::Once | Self::OsEnv | Self::Auth { .. } => true,
            Self::Env(source) => source.visibility == crate::env::Visibility::Private,
            Self::InPlace { .. } | Self::Global | Self::Cli | Self::Dynamic | Self::Request => {
                false
            }
        }
    }
}
