use std::path::Path;

use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::exchange::{RequestOptions, ResolvedRequest};
use crate::span::Span;
use crate::syntax::{DirectiveKind, ParsedFile, Request, RequestStatus, VariableRef};

use super::scope::{Problem, Scope};
use super::{ResolveContext, Resolved, ResolvedVariable, body, template, url};

/// What to do with a reference that has no value.
#[derive(Clone, Copy)]
pub(super) enum Missing {
    Error,
    /// Leave `{{name}}` in place, as `ijhttp` does in file bodies.
    Keep,
}

/// What [`Resolver::substitute`] produces.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// The text to send; problems are errors.
    Send,
    /// What a pre-request handler sees as substituted: unknown references stay as written and
    /// nothing is an error.
    Substituted,
    /// The text as written; only file paths are substituted, to find the file.
    Raw,
}

pub(super) struct Resolver<'a> {
    pub ctx: &'a ResolveContext,
    pub mode: Mode,
    pub(super) scope: Scope<'a>,
    pub errors: Vec<Diagnostic>,
    variables: Vec<ResolvedVariable>,
}

impl<'a> Resolver<'a> {
    fn new(file: &'a ParsedFile, ctx: &'a ResolveContext) -> Self {
        Self::with_mode(file, ctx, Mode::Send)
    }

    pub(super) fn with_mode(file: &'a ParsedFile, ctx: &'a ResolveContext, mode: Mode) -> Self {
        Self {
            ctx,
            mode,
            scope: Scope::new(file, ctx),
            errors: Vec::new(),
            variables: Vec::new(),
        }
    }

    /// Replaces every `{{…}}` in `text`, recording provenance and errors.
    pub fn substitute(
        &mut self,
        text: &str,
        refs: &[&VariableRef],
        fallback: Span,
        missing: Missing,
    ) -> String {
        if self.mode == Mode::Raw {
            return text.to_owned();
        }
        let occurrences = template::scan(text);
        let spans = template::spans(&occurrences, refs, fallback);
        let mut values = Vec::with_capacity(occurrences.len());
        for (occ, span) in occurrences.iter().zip(spans) {
            values.push(match self.scope.lookup(&occ.name, span, true) {
                Ok(found) => {
                    self.variables.push(ResolvedVariable {
                        name: occ.name.clone(),
                        value: found.value.clone(),
                        source: found.source,
                        span,
                    });
                    Some(found.value)
                }
                Err(_) if self.mode == Mode::Substituted => None,
                Err(Problem::Missing(message)) => {
                    if let Missing::Error = missing {
                        self.errors.push(Diagnostic::error(
                            DiagnosticKind::MissingVariable,
                            span,
                            message,
                        ));
                    }
                    None
                }
                Err(Problem::Fatal(diagnostic)) if keeps_literal(missing, &diagnostic) => None,
                Err(Problem::Fatal(diagnostic)) => {
                    self.errors.push(diagnostic);
                    None
                }
            });
        }
        template::substitute(text, &occurrences, |idx| values[idx].clone())
    }

    /// [`Self::substitute`] for a path that must be read even in [`Mode::Raw`].
    pub fn substitute_path(&mut self, text: &str, refs: &[&VariableRef], fallback: Span) -> String {
        let mode = self.mode;
        if mode == Mode::Raw {
            self.mode = Mode::Substituted;
        }
        let path = self.substitute(text, refs, fallback, Missing::Error);
        self.mode = mode;
        path
    }
}

/// File bodies keep unsupported `{{$…}}` as written, like undefined names;
/// other fatal problems (such as an untrusted `$env`) still fail the request.
fn keeps_literal(missing: Missing, diagnostic: &Diagnostic) -> bool {
    matches!(missing, Missing::Keep) && diagnostic.kind == DiagnosticKind::UnsupportedVariable
}

/// Substitutes the `{{…}}` references of `text` outside a request's URL,
/// headers and body (e.g. a `>> path` or an auth configuration value), with
/// the same lookup rules as [`resolve`]. `refs` are the parser's references
/// inside `text`; `fallback` is the span used when they do not line up.
///
/// # Errors
///
/// All error diagnostics found.
pub fn resolve_text(
    file: &ParsedFile,
    ctx: &ResolveContext,
    text: &str,
    refs: &[VariableRef],
    fallback: Span,
) -> Result<(String, Vec<String>), Vec<Diagnostic>> {
    let mut resolver = Resolver::new(file, ctx);
    let refs: Vec<&VariableRef> = refs.iter().collect();
    let value = resolver.substitute(text, &refs, fallback, Missing::Error);
    let Resolver {
        scope, mut errors, ..
    } = resolver;
    errors.extend(scope.errors);
    if errors.is_empty() {
        Ok((value, scope.secrets))
    } else {
        errors.sort_by_key(|d| d.span.start.offset);
        Err(errors)
    }
}

/// The URL of `request` with every reference that resolves substituted and the others left as
/// written (`{{id}}`), for matching against a spec without sending. Errors are ignored, since a
/// request that cannot be sent yet still names an operation. Not made absolute or encoded, and
/// it may hold private values: never show it.
#[must_use]
pub fn preview_url(file: &ParsedFile, request: &Request, ctx: &ResolveContext) -> String {
    let mut resolver = Resolver::new(file, ctx);
    let refs: Vec<&VariableRef> = request.url.variables.iter().collect();
    resolver.substitute(&request.url.text, &refs, request.url.span, Missing::Keep)
}

/// Resolves one request of `file`.
///
/// # Errors
///
/// All error diagnostics found; the request must not be sent.
pub fn resolve(
    file: &ParsedFile,
    request: &Request,
    ctx: &ResolveContext,
) -> Result<Resolved, Vec<Diagnostic>> {
    check_status(request)?;
    let mut resolver = Resolver::new(file, ctx);
    let url_refs: Vec<&VariableRef> = request.url.variables.iter().collect();
    let url_text = resolver.substitute(
        &request.url.text,
        &url_refs,
        request.url.span,
        Missing::Error,
    );
    let url_ok = resolver.errors.is_empty();
    let headers: Vec<(String, String)> = request
        .headers
        .iter()
        .map(|header| {
            let refs: Vec<&VariableRef> = header.variables.iter().collect();
            let value = resolver.substitute(
                &header.value.value,
                &refs,
                header.value.span,
                Missing::Error,
            );
            (header.name.value.clone(), value)
        })
        .collect();
    let base = file.path.parent().unwrap_or(Path::new(""));
    let body = request
        .body
        .as_ref()
        .map(|b| body::build(&mut resolver, base, b));
    let url = if url_ok {
        final_url(&mut resolver, request, &url_text, &headers)
    } else {
        None
    };
    finish(resolver, request, url, headers, body)
}

fn final_url(
    resolver: &mut Resolver<'_>,
    request: &Request,
    text: &str,
    headers: &[(String, String)],
) -> Option<String> {
    let host = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.as_str());
    let raw = request
        .directives
        .iter()
        .any(|d| d.kind == DirectiveKind::NoAutoEncoding);
    url::finalize(text, host, raw)
        .map_err(|message| {
            let span = request.url.span;
            resolver
                .errors
                .push(Diagnostic::error(DiagnosticKind::InvalidUrl, span, message));
        })
        .ok()
}

fn finish(
    resolver: Resolver<'_>,
    request: &Request,
    url: Option<String>,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
) -> Result<Resolved, Vec<Diagnostic>> {
    let Resolver {
        scope,
        mut errors,
        variables,
        ..
    } = resolver;
    errors.extend(scope.errors);
    errors.sort_by_key(|d| d.span.start.offset);
    let Some(url) = url.filter(|_| errors.is_empty()) else {
        return Err(errors);
    };
    Ok(Resolved {
        request: ResolvedRequest {
            method: request.method.value.clone(),
            url,
            headers,
            body,
            options: options(request, &resolver.ctx.request_defaults),
        },
        variables,
        warnings: scope.warnings,
        secrets: scope.secrets,
    })
}

fn check_status(request: &Request) -> Result<(), Vec<Diagnostic>> {
    let (kind, message) = match request.status {
        RequestStatus::Ready => return Ok(()),
        RequestStatus::Invalid => (
            DiagnosticKind::RequestInvalid,
            format!("request {} has syntax errors and is not sent", request.key),
        ),
        RequestStatus::Unsupported => (
            DiagnosticKind::RequestUnsupported,
            format!(
                "request {} uses a protocol relay cannot send yet",
                request.key
            ),
        ),
    };
    Err(vec![Diagnostic::error(kind, request.span, message)])
}

/// The run's network settings with the request's directives applied on top.
fn options(request: &Request, defaults: &RequestOptions) -> RequestOptions {
    let mut options = defaults.clone();
    for directive in &request.directives {
        match directive.kind {
            DirectiveKind::NoRedirect => options.follow_redirects = false,
            DirectiveKind::Timeout(duration) => options.read_timeout = duration,
            DirectiveKind::ConnectionTimeout(duration) => options.connection_timeout = duration,
            DirectiveKind::NoCookieJar => options.use_cookie_jar = false,
            DirectiveKind::NoLog | DirectiveKind::NoAutoEncoding => {}
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::syntax::parse_file;

    fn ctx() -> ResolveContext {
        let mut ctx = ResolveContext::new(PathBuf::from("/workspace"));
        ctx.cli_private_variables
            .insert("secret".to_owned(), "hidden-value".to_owned());
        ctx
    }

    #[test]
    fn resolve_text_substitutes_and_reports_secrets() {
        let file = parse_file(
            Path::new("/workspace/a.http"),
            "@dir = out\nGET http://h/x\n",
        );
        let text = "{{dir}}/{{secret}}.json";

        let (value, secrets) =
            resolve_text(&file, &ctx(), text, &[], file.requests[0].span).expect("resolves");

        assert_eq!(value, "out/hidden-value.json");
        assert_eq!(secrets, vec!["hidden-value".to_owned()]);
    }

    #[test]
    fn resolve_text_reports_missing_variables() {
        let file = parse_file(Path::new("/workspace/a.http"), "GET http://h/x\n");

        let errors =
            resolve_text(&file, &ctx(), "{{nope}}", &[], file.requests[0].span).expect_err("fails");

        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].kind, DiagnosticKind::MissingVariable);
    }
}
