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

pub(super) struct Resolver<'a> {
    pub ctx: &'a ResolveContext,
    scope: Scope<'a>,
    pub errors: Vec<Diagnostic>,
    variables: Vec<ResolvedVariable>,
}

impl<'a> Resolver<'a> {
    fn new(file: &'a ParsedFile, ctx: &'a ResolveContext) -> Self {
        Self {
            ctx,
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
}

/// File bodies keep unsupported `{{$…}}` as written, like undefined names;
/// other fatal problems (such as an untrusted `$env`) still fail the request.
fn keeps_literal(missing: Missing, diagnostic: &Diagnostic) -> bool {
    matches!(missing, Missing::Keep) && diagnostic.kind == DiagnosticKind::UnsupportedVariable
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
            options: options(request),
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

fn options(request: &Request) -> RequestOptions {
    let mut options = RequestOptions::default();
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
