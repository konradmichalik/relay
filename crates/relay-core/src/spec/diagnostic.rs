use std::fmt;

use serde::Serialize;

use crate::diagnostic::Severity;

/// Where something sits in a spec source. `line` and `column` are 1-based.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLocation {
    /// The file path as given to the loader, or the label passed to [`super::load_bytes`].
    pub source: String,
    pub line: usize,
    pub column: usize,
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.source, self.line, self.column)
    }
}

/// Stable identifiers for spec diagnostics; [`SpecDiagnosticKind::code`] never changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecDiagnosticKind {
    /// The file cannot be read.
    Unreadable,
    /// Not valid JSON or YAML.
    InvalidSyntax,
    /// Valid data without an `openapi` or `swagger` root key.
    NotASpec,
    /// An `openapi` or `swagger` version relay does not read.
    UnsupportedVersion,
    /// Part of the spec has the wrong shape; that part is skipped.
    InvalidStructure,
    /// A `$ref` whose target does not exist.
    UnresolvedRef,
    /// A `$ref` to a file outside the workspace, not loaded without trust.
    RefOutsideWorkspace,
    /// A `$ref` to a URL; relay never fetches them while loading.
    RemoteRef,
}

impl SpecDiagnosticKind {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Unreadable => "spec.unreadable",
            Self::InvalidSyntax => "spec.invalid_syntax",
            Self::NotASpec => "spec.not_a_spec",
            Self::UnsupportedVersion => "spec.unsupported_version",
            Self::InvalidStructure => "spec.invalid_structure",
            Self::UnresolvedRef => "spec.unresolved_ref",
            Self::RefOutsideWorkspace => "spec.ref_outside_workspace",
            Self::RemoteRef => "spec.remote_ref",
        }
    }
}

/// A problem found while loading a spec. Loaders return one as the error when the
/// spec cannot be used at all (concept §7.6 "Spec invalid"), and collect the rest
/// as warnings in [`super::Spec::diagnostics`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecDiagnostic {
    pub kind: SpecDiagnosticKind,
    pub severity: Severity,
    pub message: String,
    /// Missing when the problem has no position, such as an unreadable file.
    pub location: Option<SourceLocation>,
    /// The file or label the problem belongs to, also when there is no line.
    pub source: String,
}

impl SpecDiagnostic {
    pub(crate) fn error(
        kind: SpecDiagnosticKind,
        source: &str,
        location: Option<SourceLocation>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            severity: Severity::Error,
            message: message.into(),
            location,
            source: source.to_owned(),
        }
    }

    pub(crate) fn warning(
        kind: SpecDiagnosticKind,
        source: &str,
        location: Option<SourceLocation>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(kind, source, location, message)
        }
    }
}

impl fmt::Display for SpecDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.location {
            Some(location) => write!(f, "{location}: {}", self.message),
            None => write!(f, "{}: {}", self.source, self.message),
        }
    }
}

impl std::error::Error for SpecDiagnostic {}
