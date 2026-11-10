use serde_json::{Map, Value};

use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::env::AuthConfig;
use crate::resolve::{ResolveContext, resolve_text};
use crate::span::Span;
use crate::syntax::ParsedFile;

/// An auth configuration with its variables substituted.
pub(super) struct Settings {
    pub flow: Flow,
    pub use_id_token: bool,
    /// Secret values met while substituting, plus client secret and password.
    pub secrets: Vec<String>,
}

pub(super) enum Flow {
    Mock {
        token: String,
        id_token: Option<String>,
    },
    Grant(Grant),
}

/// Everything that goes into a token request; equal grants share a cached token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Grant {
    pub token_url: String,
    /// `grant_type` and, for the password grant, `username` and `password`.
    pub fields: Vec<(String, String)>,
    pub scope: Option<String>,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub placement: Placement,
    pub parameters: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
}

/// The `Client Credentials` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Placement {
    Basic,
    InBody,
    None,
}

/// Reads one auth configuration; `span` is where the request refers to it.
pub(super) fn settings(
    file: &ParsedFile,
    ctx: &ResolveContext,
    config: &AuthConfig,
    span: Span,
) -> Result<Settings, Vec<Diagnostic>> {
    let mut reader = Reader {
        file,
        ctx,
        id: &config.id,
        raw: config.raw.as_object().cloned().unwrap_or_default(),
        span,
        secrets: Vec::new(),
    };
    let use_id_token = reader.raw.get("Use ID Token").and_then(Value::as_bool) == Some(true);
    let flow = match config.auth_type.as_deref() {
        Some("Mock") => Flow::Mock {
            token: reader.required("Token")?,
            id_token: reader.optional("ID Token")?,
        },
        Some("OAuth2") => Flow::Grant(reader.grant()?),
        other => {
            let message = format!(
                "auth configuration `{}` has type {}; relay supports `OAuth2` and `Mock`",
                config.id,
                other.map_or_else(|| "none".to_owned(), |t| format!("`{t}`")),
            );
            return Err(reader.error(DiagnosticKind::UnsupportedAuthGrant, message));
        }
    };
    if let Flow::Grant(grant) = &flow {
        reader.secrets.extend(grant.client_secret.iter().cloned());
        reader.secrets.extend(
            grant
                .fields
                .iter()
                .filter(|(key, _)| key == "password")
                .map(|(_, value)| value.clone()),
        );
    }
    Ok(Settings {
        flow,
        use_id_token,
        secrets: reader.secrets,
    })
}

struct Reader<'a> {
    file: &'a ParsedFile,
    ctx: &'a ResolveContext,
    id: &'a str,
    raw: Map<String, Value>,
    span: Span,
    secrets: Vec<String>,
}

impl Reader<'_> {
    fn grant(&mut self) -> Result<Grant, Vec<Diagnostic>> {
        let grant_type = self.optional("Grant Type")?.unwrap_or_default();
        let mut fields = Vec::new();
        if grant_type.eq_ignore_ascii_case("Client Credentials") {
            fields.push(pair("grant_type", "client_credentials"));
        } else if grant_type.eq_ignore_ascii_case("Password") {
            fields.push(pair("grant_type", "password"));
            fields.push(("username".to_owned(), self.required("Username")?));
            fields.push(("password".to_owned(), self.required("Password")?));
        } else {
            let message = format!(
                "auth configuration `{}` uses grant type `{grant_type}`; relay supports \
                 `Client Credentials` and `Password` (interactive grants are not available \
                 in the CLI)",
                self.id
            );
            return Err(self.error(DiagnosticKind::UnsupportedAuthGrant, message));
        }
        let placement = self.placement()?;
        let client_secret = match placement {
            Placement::None => None,
            Placement::Basic | Placement::InBody => Some(self.required("Client Secret")?),
        };
        Ok(Grant {
            token_url: self.required("Token URL")?,
            fields,
            scope: self.optional("Scope")?,
            client_id: self.required("Client ID")?,
            client_secret,
            placement,
            parameters: self.token_request_values("Custom Request Parameters")?,
            headers: self.token_request_values("Custom Request Headers")?,
        })
    }

    fn placement(&mut self) -> Result<Placement, Vec<Diagnostic>> {
        match self.optional("Client Credentials")?.as_deref() {
            None | Some("basic") => Ok(Placement::Basic),
            Some("in body") => Ok(Placement::InBody),
            Some("none") => Ok(Placement::None),
            Some(other) => {
                let message = format!(
                    "`Client Credentials` of auth configuration `{}` is `{other}`; use \
                     `basic`, `in body` or `none`",
                    self.id
                );
                Err(self.error(DiagnosticKind::AuthFailed, message))
            }
        }
    }

    /// Entries of a `Custom Request …` object that apply to the token request:
    /// plain strings, arrays (one entry per element) and `{Value, Use}` objects
    /// whose `Use` is `Everywhere` (the default) or `In Token Request`.
    fn token_request_values(
        &mut self,
        key: &str,
    ) -> Result<Vec<(String, String)>, Vec<Diagnostic>> {
        let Some(Value::Object(entries)) = self.raw.get(key).cloned() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (name, value) in entries {
            let value = match &value {
                Value::Object(spec) => {
                    let scope = spec.get("Use").and_then(Value::as_str);
                    if !matches!(scope, None | Some("Everywhere" | "In Token Request")) {
                        continue;
                    }
                    spec.get("Value").cloned().unwrap_or(Value::Null)
                }
                _ => value,
            };
            let items = match value {
                Value::Array(items) => items,
                single => vec![single],
            };
            for item in items {
                let Some(text) = item.as_str() else { continue };
                out.push((name.clone(), self.substitute(text)?));
            }
        }
        Ok(out)
    }

    fn required(&mut self, key: &str) -> Result<String, Vec<Diagnostic>> {
        match self.optional(key)? {
            Some(value) if !value.is_empty() => Ok(value),
            _ => {
                let message = format!("auth configuration `{}` has no `{key}`", self.id);
                Err(self.error(DiagnosticKind::AuthFailed, message))
            }
        }
    }

    fn optional(&mut self, key: &str) -> Result<Option<String>, Vec<Diagnostic>> {
        match self.raw.get(key).and_then(Value::as_str).map(str::to_owned) {
            Some(text) => self.substitute(&text).map(Some),
            None => Ok(None),
        }
    }

    fn substitute(&mut self, text: &str) -> Result<String, Vec<Diagnostic>> {
        let (value, secrets) =
            resolve_text(self.file, self.ctx, text, &[], self.span).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|d| Diagnostic {
                        message: format!("auth configuration `{}`: {}", self.id, d.message),
                        span: self.span,
                        ..d
                    })
                    .collect::<Vec<_>>()
            })?;
        self.secrets.extend(secrets);
        Ok(value)
    }

    fn error(&self, kind: DiagnosticKind, message: String) -> Vec<Diagnostic> {
        vec![Diagnostic::error(kind, self.span, message)]
    }
}

fn pair(key: &str, value: &str) -> (String, String) {
    (key.to_owned(), value.to_owned())
}
