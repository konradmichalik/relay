//! Which operations have requests (concept §7.4 "Generate"): "9 of 24 endpoints
//! have requests", for `relay spec coverage` and the app.
//!
//! A request is matched by its resolved URL. When it does not resolve (no
//! environment, a variable set at run time), every `{{…}}` becomes a placeholder
//! segment and a leading one is taken for the host ([`template_url`]), so
//! `{{host}}/books/{{id}}` still counts for `GET /books/{id}`.

use serde_json::{Value, json};

use super::{Spec, SpecMatch};
use crate::resolve::{ResolveContext, resolve};
use crate::syntax::{ParsedFile, RequestStatus};

/// Version of the `relay spec coverage --json` document; same rules as `docs/output-schema.md`.
pub const COVERAGE_SCHEMA_VERSION: u32 = 1;

/// A request as coverage sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageRequest {
    /// `file#key`, as in run results.
    pub id: String,
    pub file: String,
    /// Line of the request line, 1-based.
    pub line: usize,
    pub method: String,
    /// The resolved URL, or the [`template_url`] of the written one.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationCoverage {
    /// Index into [`Spec::operations`].
    pub operation: usize,
    pub requests: Vec<CoverageRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    /// Every operation in spec order, with the requests that reach it.
    pub operations: Vec<OperationCoverage>,
    pub not_in_spec: Vec<CoverageRequest>,
}

impl Coverage {
    #[must_use]
    pub fn covered(&self) -> usize {
        self.operations
            .iter()
            .filter(|op| !op.requests.is_empty())
            .count()
    }

    #[must_use]
    pub fn total(&self) -> usize {
        self.operations.len()
    }

    /// The `relay spec coverage --json` document; `file` names the spec as given.
    #[must_use]
    pub fn to_json(&self, spec: &Spec, file: &str) -> Value {
        let request = |r: &CoverageRequest| json!({ "id": r.id, "file": r.file, "line": r.line });
        let requests: usize = self.operations.iter().map(|op| op.requests.len()).sum();
        json!({
            "schemaVersion": COVERAGE_SCHEMA_VERSION,
            "spec": {
                "file": file,
                "title": spec.title,
                "version": spec.api_version,
            },
            "counts": {
                "operations": self.total(),
                "covered": self.covered(),
                "requests": requests + self.not_in_spec.len(),
                "notInSpec": self.not_in_spec.len(),
            },
            "operations": self.operations.iter().map(|op| {
                let operation = &spec.operations[op.operation];
                json!({
                    "method": operation.method,
                    "path": operation.path,
                    "operationId": operation.operation_id,
                    "summary": operation.summary,
                    "deprecated": operation.deprecated,
                    "requests": op.requests.iter().map(request).collect::<Vec<_>>(),
                })
            }).collect::<Vec<_>>(),
            "notInSpec": self.not_in_spec.iter().map(|r| json!({
                "id": r.id,
                "file": r.file,
                "line": r.line,
                "method": r.method,
                "url": r.url,
            })).collect::<Vec<_>>(),
        })
    }
}

/// Matches every request; an ambiguous one counts for each candidate.
#[must_use]
pub fn coverage(spec: &Spec, requests: impl IntoIterator<Item = CoverageRequest>) -> Coverage {
    let mut operations: Vec<OperationCoverage> = (0..spec.operations.len())
        .map(|operation| OperationCoverage {
            operation,
            requests: Vec::new(),
        })
        .collect();
    let mut not_in_spec = Vec::new();
    for request in requests {
        match spec.match_request(&request.method, &request.url) {
            SpecMatch::Matched(found) => operations[found.operation].requests.push(request),
            SpecMatch::Ambiguous { candidates } => {
                for candidate in candidates {
                    operations[candidate.operation]
                        .requests
                        .push(request.clone());
                }
            }
            SpecMatch::NotInSpec { .. } => not_in_spec.push(request),
        }
    }
    Coverage {
        operations,
        not_in_spec,
    }
}

/// The requests of a parsed file; `display` is the file as shown in ids.
#[must_use]
pub fn coverage_requests(
    parsed: &ParsedFile,
    display: &str,
    ctx: &ResolveContext,
) -> Vec<CoverageRequest> {
    parsed
        .requests
        .iter()
        .filter(|request| request.status != RequestStatus::Invalid)
        .map(|request| {
            let (method, url) = match resolve(parsed, request, ctx) {
                Ok(resolved) => (resolved.request.method, resolved.request.url),
                Err(_) => (
                    request.method.value.to_ascii_uppercase(),
                    template_url(&request.url.text),
                ),
            };
            CoverageRequest {
                id: format!("{display}#{}", request.key.trim_start_matches('#')),
                file: display.to_owned(),
                line: request.url.span.start.line,
                method,
                url,
            }
        })
        .collect()
}

/// `{{host}}/books/{{id}}` becomes `/books/x`: a leading variable is the host, every other
/// one a placeholder that fills one path segment.
#[must_use]
pub fn template_url(text: &str) -> String {
    let rest = match text.strip_prefix("{{") {
        Some(after) if !text.contains("://") => {
            after.find("}}").map_or(text, |end| &after[end + 2..])
        }
        _ => text,
    };
    let mut out = String::with_capacity(rest.len());
    let mut remaining = rest;
    while let Some(start) = remaining.find("{{") {
        out.push_str(&remaining[..start]);
        let Some(end) = remaining[start..].find("}}") else {
            remaining = &remaining[start..];
            break;
        };
        out.push('x');
        remaining = &remaining[start + end + 2..];
    }
    out.push_str(remaining);
    out
}
