use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::paths::{PathError, trusted_path};
use crate::span::Span;
use crate::syntax::{Body, BodyPart};

use super::{Missing, Resolver, template};

/// Concatenates the body parts without separators, as `ijhttp` does.
pub(super) fn build(resolver: &mut Resolver<'_>, base: &Path, body: &Body) -> Vec<u8> {
    let mut out = Vec::new();
    for part in &body.parts {
        match part {
            BodyPart::Inline { text, span } => {
                let refs = template::refs_within(&body.variables, *span);
                let text = resolver.substitute(text, &refs, *span, Missing::Error);
                out.extend_from_slice(text.as_bytes());
            }
            BodyPart::File { path, span } => {
                let refs = template::refs_within(&body.variables, path.span);
                let path = resolver.substitute(&path.value, &refs, path.span, Missing::Error);
                if let Some(bytes) = file_part(resolver, base, &path, *span) {
                    out.extend_from_slice(&bytes);
                }
            }
        }
    }
    out
}

/// File contents with variables substituted; undefined names stay as
/// written. Non-UTF-8 files are sent unchanged.
fn file_part(resolver: &mut Resolver<'_>, base: &Path, path: &str, span: Span) -> Option<Vec<u8>> {
    let bytes = match read_trusted(resolver, &base.join(path), span) {
        Ok(bytes) => bytes,
        Err(diagnostic) => {
            resolver.errors.push(diagnostic);
            return None;
        }
    };
    match String::from_utf8(bytes) {
        Ok(text) => Some(
            resolver
                .substitute(&text, &[], span, Missing::Keep)
                .into_bytes(),
        ),
        Err(err) => Some(err.into_bytes()),
    }
}

fn read_trusted(resolver: &Resolver<'_>, path: &Path, span: Span) -> Result<Vec<u8>, Diagnostic> {
    let trust = &resolver.ctx.trust;
    let canonical = trusted_path(path, &trust.workspace_root, trust.allow_outside_workspace)
        .map_err(|err| match err {
            PathError::Missing(err) => io_error(&err, path, span),
            PathError::OutsideWorkspace => Diagnostic::error(
                DiagnosticKind::PathOutsideWorkspace,
                span,
                format!(
                    "{} is outside the workspace; allow it with `--allow-outside-workspace`",
                    path.display()
                ),
            ),
        })?;
    fs::read(&canonical).map_err(|err| io_error(&err, path, span))
}

fn io_error(err: &std::io::Error, path: &Path, span: Span) -> Diagnostic {
    if err.kind() == ErrorKind::NotFound {
        let message = format!("body file {} does not exist", path.display());
        return Diagnostic::error(DiagnosticKind::MissingFile, span, message);
    }
    let message = format!("cannot read body file {}: {err}", path.display());
    Diagnostic::error(DiagnosticKind::UnreadableFile, span, message)
}
