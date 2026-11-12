//! OAuth 2.0 tokens for `{{$auth.token("id")}}` and `{{$auth.idToken("id")}}`
//! (concept §5.1, §11.3; the `IntelliJ` help page "OAuth 2.0 authorization").
//!
//! Auth configurations live under `Security.Auth` of the selected environment
//! ([`crate::env::AuthConfig`]). Supported, non-interactive:
//!
//! - `"Type": "Mock"` with `Token` and optional `ID Token`; nothing is sent.
//! - `"Type": "OAuth2"` with `"Grant Type"` `Client Credentials` or `Password`:
//!   a form-encoded `POST` to `Token URL` with `grant_type`, `username` and
//!   `password` (password grant), `scope`, and client authentication per
//!   `Client Credentials`: `basic` (default, `Authorization: Basic` over
//!   `client_id:client_secret`), `in body` (`client_id` and `client_secret`
//!   fields) or `none` (only `client_id`). `Custom Request Parameters` and
//!   `Custom Request Headers` apply when their `Use` is `Everywhere` (or
//!   missing) or `In Token Request`; array values repeat the parameter.
//! - `"Use ID Token": true` makes `$auth.token` return the ID token.
//!
//! String values of a configuration may contain `{{…}}`, resolved like the
//! request (private env values, `-P`, in-place variables). Tokens, client
//! secrets and passwords are secret: tokens are masked in outputs, and error
//! messages never repeat the secrets or the token endpoint's response body.
//!
//! [`TokenCache::prepare`] runs before a request is resolved, because fetching
//! a token is asynchronous and resolving is not. It acquires the tokens the
//! request refers to in its URL, headers and inline body, directly or through
//! in-place variables, and caches them per run by auth id until `expires_in`
//! has passed (without `expires_in`, for the whole run).
//!
//! # Assumptions (`ijhttp` has no OAuth support, so nothing was compared)
//!
//! - `basic` client authentication sends `client_id:client_secret` without
//!   form-encoding them first (RFC 6749 §2.3.1 asks for it; common servers
//!   accept both for plain ASCII values).
//! - `Acquire Automatically` is ignored: a run acquires tokens automatically,
//!   because there is no manual step in the CLI. Refresh tokens are not used;
//!   an expired token is fetched again.
//! - `Custom Request Headers` with `Use: Everywhere` go to the token request
//!   only, not to the request that uses the token.
//! - `$auth.*` inside `< file` bodies is not acquired and fails with
//!   `resolve.auth_failed`.
//! - Authorization Code, Device Authorization and Implicit are refused with
//!   `resolve.unsupported_auth_grant`; they need a browser (GUI, later).

mod config;
mod reference;
mod token;

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::engine::Engine;
use crate::resolve::{Masker, ResolveContext};
use crate::span::Span;
use crate::syntax::{ParsedFile, Request};

use config::{Flow, Grant};
pub(crate) use reference::{TokenKind, parse_reference};

/// Tokens of one auth configuration, as `$auth.*` reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthToken {
    pub access_token: String,
    pub id_token: Option<String>,
    /// `"Use ID Token": true`: `$auth.token` returns the ID token.
    pub use_id_token: bool,
}

impl AuthToken {
    pub(crate) fn value(&self, kind: TokenKind) -> Option<&str> {
        match (kind, self.use_id_token) {
            (TokenKind::Access, false) => Some(&self.access_token),
            (TokenKind::Access, true) | (TokenKind::Id, _) => self.id_token.as_deref(),
        }
    }
}

pub(crate) fn unknown_message(id: &str) -> String {
    format!(
        "unknown auth configuration `{id}`; define it under `Security.Auth` of the selected \
         environment"
    )
}

struct Cached {
    grant: Grant,
    token: AuthToken,
    expires_at: Option<Instant>,
}

/// Tokens fetched during one run, keyed by auth id.
#[derive(Default)]
pub struct TokenCache {
    entries: HashMap<String, Cached>,
}

impl TokenCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Acquires the tokens `request` refers to (cached ones while valid) and
    /// stores them in `ctx.auth_tokens`, replacing earlier ones, so that
    /// [`crate::resolve::resolve`] can substitute them.
    ///
    /// # Errors
    ///
    /// `resolve.unknown_auth`, `resolve.unsupported_auth_grant`,
    /// `resolve.auth_failed` or variable errors from the configuration; the
    /// request must not be sent.
    pub async fn prepare<E: Engine>(
        &mut self,
        engine: &E,
        file: &ParsedFile,
        request: &Request,
        ctx: &mut ResolveContext,
    ) -> Result<(), Vec<Diagnostic>> {
        let mut tokens = BTreeMap::new();
        let mut errors = Vec::new();
        for (id, span) in reference::referenced(file, request) {
            match self.acquire(engine, file, ctx, &id, span).await {
                Ok(token) => {
                    tokens.insert(id, token);
                }
                Err(found) => errors.extend(found),
            }
        }
        ctx.auth_tokens = tokens;
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    async fn acquire<E: Engine>(
        &mut self,
        engine: &E,
        file: &ParsedFile,
        ctx: &ResolveContext,
        id: &str,
        span: Span,
    ) -> Result<AuthToken, Vec<Diagnostic>> {
        // Private configurations come last and win, like private values.
        let Some(config) = ctx.env.auth.iter().rev().find(|c| c.id == id) else {
            let error = Diagnostic::error(DiagnosticKind::UnknownAuth, span, unknown_message(id));
            return Err(vec![error]);
        };
        let settings = config::settings(file, ctx, config, span)?;
        let use_id_token = settings.use_id_token;
        let grant = match settings.flow {
            Flow::Mock { token, id_token } => {
                return Ok(AuthToken {
                    access_token: token,
                    id_token,
                    use_id_token,
                });
            }
            Flow::Grant(grant) => grant,
        };
        if let Some(cached) = self
            .entries
            .get(id)
            .filter(|c| c.grant == grant && c.valid())
        {
            return Ok(AuthToken {
                use_id_token,
                ..cached.token.clone()
            });
        }
        let masker = Masker::new(&settings.secrets);
        let issued = token::fetch(engine, id, &grant, &ctx.request_defaults, &masker)
            .await
            .map_err(|message| {
                vec![Diagnostic::error(DiagnosticKind::AuthFailed, span, message)]
            })?;
        let token = AuthToken {
            access_token: issued.access_token,
            id_token: issued.id_token,
            use_id_token,
        };
        let expires_at = issued.expires_in.map(|ttl| Instant::now() + ttl);
        self.entries.insert(
            id.to_owned(),
            Cached {
                grant,
                token: token.clone(),
                expires_at,
            },
        );
        Ok(token)
    }
}

impl Cached {
    fn valid(&self) -> bool {
        self.expires_at.is_none_or(|at| Instant::now() < at)
    }
}
