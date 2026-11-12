//! What workspace trust would unlock (concept §12.1, M2-15): the `$env.*` names the files read
//! and the files they reference outside a file's trust root. The checks are the ones a run
//! applies without trust ([`trusted_path`], the `>>` check in [`super::redirect`]), so the list
//! names what would fail.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::files::{read_and_parse, trust_root};
use super::redirect;
use crate::diagnostic::DiagnosticKind;
use crate::paths::{PathError, trusted_path};
use crate::resolve::ResolveContext;
use crate::syntax::{BodyPart, HandlerKind, ParsedFile, Request};

/// Sorted and deduplicated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustNeeds {
    /// `NAME` of every `{{$env.NAME}}`.
    pub env_names: Vec<String>,
    /// Body files, handler files and `>>` targets outside the trust root, as written.
    pub outside_paths: Vec<String>,
}

/// Scans `files`; unreadable files contribute nothing.
#[must_use]
pub fn trust_needs(files: &[PathBuf]) -> TrustNeeds {
    let mut env_names = BTreeSet::new();
    let mut outside_paths = BTreeSet::new();
    for path in files {
        let Ok(parsed) = read_and_parse(path) else {
            continue;
        };
        env_names.extend(
            parsed
                .variable_refs()
                .filter_map(|r| r.name.trim().strip_prefix("$env.").map(str::to_owned)),
        );
        let ctx = ResolveContext::new(trust_root(path));
        for request in &parsed.requests {
            outside_paths.extend(outside_references(&parsed, request, &ctx));
        }
    }
    TrustNeeds {
        env_names: env_names.into_iter().collect(),
        outside_paths: outside_paths.into_iter().collect(),
    }
}

fn outside_references(parsed: &ParsedFile, request: &Request, ctx: &ResolveContext) -> Vec<String> {
    let dir = parsed.path.parent().unwrap_or(Path::new(""));
    let root = &ctx.trust.workspace_root;
    let bodies = request.body.iter().flat_map(|body| &body.parts);
    let body_files = bodies.filter_map(|part| match part {
        // A path with variables depends on the environment; sending reports it.
        BodyPart::File { path, .. } if !path.value.contains("{{") => Some(&path.value),
        _ => None,
    });
    let handler_files = request
        .pre_request_handlers
        .iter()
        .chain(&request.response_handlers)
        .filter_map(|handler| match &handler.kind {
            HandlerKind::File { path } => Some(&path.value),
            HandlerKind::Script { .. } => None,
        });
    let mut outside: Vec<String> = body_files
        .chain(handler_files)
        .filter(|written| {
            matches!(
                trusted_path(&dir.join(written), root, false),
                Err(PathError::OutsideWorkspace)
            )
        })
        .cloned()
        .collect();
    if let (Err(error), Some(target)) = (
        redirect::plan(parsed, request, ctx),
        &request.response_redirect,
    ) && error.kind == DiagnosticKind::PathOutsideWorkspace.code()
    {
        outside.push(target.path.value.clone());
    }
    outside
}
