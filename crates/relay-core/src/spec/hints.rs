//! Pre-send hints (concept §7.4): a request compared with its operation before
//! anything is sent. Warnings only; they never block a send or fail a check.

use percent_encoding::percent_decode_str;
use serde_json::Value;

use super::model::{Operation, ParameterLocation};
use super::translate::Direction;
use super::validate::validate;
use super::{Spec, SpecMatch};
use crate::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use crate::exchange::ResolvedRequest;
use crate::syntax::Request;

/// Stable codes of the spec hints; `spec.*` never changes an exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecHint {
    UnknownEndpoint,
    AmbiguousEndpoint,
    MissingParameter,
    MissingBody,
    MissingBodyField,
}

impl SpecHint {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::UnknownEndpoint => "spec.unknown_endpoint",
            Self::AmbiguousEndpoint => "spec.ambiguous_endpoint",
            Self::MissingParameter => "spec.missing_parameter",
            Self::MissingBody => "spec.missing_body",
            Self::MissingBodyField => "spec.missing_body_field",
        }
    }
}

/// What the spec says is missing from `resolved`, located in `request`.
#[must_use]
pub fn request_hints(
    spec: &Spec,
    request: &Request,
    resolved: &ResolvedRequest,
) -> Vec<Diagnostic> {
    let url_span = request.url.span;
    let hint = |kind, severity, span, message: String| Diagnostic {
        kind: DiagnosticKind::Spec(kind),
        severity,
        message,
        span,
    };
    let operation = match spec.match_request(&resolved.method, &resolved.url) {
        SpecMatch::Matched(found) => &spec.operations[found.operation],
        SpecMatch::Ambiguous { candidates } => {
            let names: Vec<String> = candidates
                .iter()
                .map(|c| spec.operations[c.operation].label())
                .collect();
            let message = format!("matches several operations: {}", names.join("; "));
            return vec![hint(
                SpecHint::AmbiguousEndpoint,
                Severity::Hint,
                url_span,
                message,
            )];
        }
        SpecMatch::NotInSpec { methods } => {
            let documented = if methods.is_empty() {
                String::new()
            } else {
                format!(" (documented: {})", methods.join(", "))
            };
            let message = format!(
                "{} {} is not in the spec{documented}",
                resolved.method.to_ascii_uppercase(),
                path_of(&resolved.url)
            );
            return vec![hint(
                SpecHint::UnknownEndpoint,
                Severity::Warning,
                url_span,
                message,
            )];
        }
    };
    let name = format!("{} {}", operation.method, operation.path);
    let mut found: Vec<Diagnostic> = missing_parameters(operation, resolved)
        .into_iter()
        .map(|missing| {
            let message = format!("{missing} is required by {name}");
            hint(
                SpecHint::MissingParameter,
                Severity::Warning,
                url_span,
                message,
            )
        })
        .collect();
    let body_span = request.body.as_ref().map_or(url_span, |body| body.span);
    found.extend(
        body_hints(spec, operation, resolved)
            .into_iter()
            .map(|missing| match missing {
                Missing::Body => hint(
                    SpecHint::MissingBody,
                    Severity::Warning,
                    url_span,
                    format!("{name} requires a request body"),
                ),
                Missing::Field(path) => hint(
                    SpecHint::MissingBodyField,
                    Severity::Warning,
                    body_span,
                    format!("body field `{path}` is required by {name}"),
                ),
            }),
    );
    found
}

/// Each required parameter that was not sent, as "query parameter `q`" or "header `Authorization`".
fn missing_parameters(operation: &Operation, resolved: &ResolvedRequest) -> Vec<String> {
    let query = query_names(&resolved.url);
    let has_header = |name: &str| {
        resolved
            .headers
            .iter()
            .any(|(given, _)| given.eq_ignore_ascii_case(name))
    };
    let cookies: Vec<String> = resolved
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
        .flat_map(|(_, value)| value.split(';'))
        .filter_map(|pair| pair.split('=').next())
        .map(|name| name.trim().to_owned())
        .collect();
    operation
        .parameters
        .iter()
        .filter(|p| p.required)
        .filter_map(|p| {
            let (present, noun) = match p.location {
                // Matching already needed every path segment.
                ParameterLocation::Path => return None,
                ParameterLocation::Query => (query.contains(&p.name), "query parameter"),
                ParameterLocation::Header => (has_header(&p.name), "header"),
                ParameterLocation::Cookie => (cookies.contains(&p.name), "cookie"),
            };
            (!present).then(|| format!("{noun} `{}`", p.name))
        })
        .collect()
}

fn query_names(url: &str) -> Vec<String> {
    let Some((_, query)) = url.split_once('?') else {
        return Vec::new();
    };
    let query = query.split('#').next().unwrap_or_default();
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let name = pair.split('=').next().unwrap_or_default();
            percent_decode_str(&name.replace('+', " "))
                .decode_utf8_lossy()
                .into_owned()
        })
        .collect()
}

fn path_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = rest.find('/').map_or("/", |idx| &rest[idx..]);
    path.split(['?', '#']).next().unwrap_or(path)
}

enum Missing {
    Body,
    Field(String),
}

fn body_hints(spec: &Spec, operation: &Operation, resolved: &ResolvedRequest) -> Vec<Missing> {
    let Some(request_body) = &operation.request_body else {
        return Vec::new();
    };
    let body = resolved.body.as_deref().filter(|body| !body.is_empty());
    let Some(body) = body else {
        return if request_body.required {
            vec![Missing::Body]
        } else {
            Vec::new()
        };
    };
    // Only JSON bodies are compared; a body that does not parse is left to the server.
    let Ok(instance) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let schema = request_body
        .content
        .iter()
        .find(|media| {
            let media = media.media_type.to_ascii_lowercase();
            media.starts_with("application/json") || media.contains("+json")
        })
        .and_then(|media| media.schema.as_ref());
    let Some(schema) = schema else {
        return Vec::new();
    };
    validate(spec, schema, &instance, Direction::Request, &str::to_owned)
        .map(|found| {
            found
                .deviations
                .into_iter()
                .filter(|d| d.keyword == "required")
                .map(|d| Missing::Field(d.path))
                .collect()
        })
        .unwrap_or_default()
}
