use crate::dialect::DialectHint;
use crate::span::Span;
use crate::spec::SpecHint;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    /// Advice that never fails a check, such as a dialect portability hint.
    Hint,
}

/// Stable diagnostic identifiers. The prefix of [`DiagnosticKind::code`]
/// decides the exit code (`docs/implementation.md` §9), so codes never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticKind {
    HeaderMissingColon,
    UnclosedHandler,
    MissingRequestLine,
    MissingUrl,
    MissingPath,
    UnsupportedProtocol,
    InvalidDirectiveValue,
    InvalidVariable,
    InvalidName,
    UnexpectedLine,
    UnclosedVariable,
    MultiplePreRequestHandlers,
    MissingVariable,
    UnsupportedVariable,
    NestingTooDeep,
    EnvNotAllowed,
    PathOutsideWorkspace,
    MissingFile,
    UnreadableFile,
    InvalidUrl,
    CollectionNotSupported,
    UnknownAuth,
    UnsupportedAuthGrant,
    AuthFailed,
    RequestInvalid,
    RequestUnsupported,
    UnknownEnvironment,
    InvalidEnvFile,
    MissingEnvFile,
    EnvFileOutsideWorkspace,
    Dialect(DialectHint),
    Spec(SpecHint),
}

impl DiagnosticKind {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::HeaderMissingColon => "parse.header_missing_colon",
            Self::UnclosedHandler => "parse.unclosed_handler",
            Self::MissingRequestLine => "parse.missing_request_line",
            Self::MissingUrl => "parse.missing_url",
            Self::MissingPath => "parse.missing_path",
            Self::UnsupportedProtocol => "parse.unsupported_protocol",
            Self::InvalidDirectiveValue => "parse.invalid_directive_value",
            Self::InvalidVariable => "parse.invalid_variable",
            Self::InvalidName => "parse.invalid_name",
            Self::UnexpectedLine => "parse.unexpected_line",
            Self::UnclosedVariable => "parse.unclosed_variable",
            Self::MultiplePreRequestHandlers => "parse.multiple_pre_request_handlers",
            Self::MissingVariable => "resolve.missing_variable",
            Self::UnsupportedVariable => "resolve.unsupported_variable",
            Self::NestingTooDeep => "resolve.nesting_too_deep",
            Self::EnvNotAllowed => "resolve.env_not_allowed",
            Self::PathOutsideWorkspace => "resolve.path_outside_workspace",
            Self::MissingFile => "resolve.missing_file",
            Self::UnreadableFile => "resolve.unreadable_file",
            Self::InvalidUrl => "resolve.invalid_url",
            Self::CollectionNotSupported => "resolve.collection_not_supported",
            Self::UnknownAuth => "resolve.unknown_auth",
            Self::UnsupportedAuthGrant => "resolve.unsupported_auth_grant",
            Self::AuthFailed => "resolve.auth_failed",
            Self::RequestInvalid => "resolve.request_invalid",
            Self::RequestUnsupported => "resolve.request_unsupported",
            Self::UnknownEnvironment => "usage.unknown_environment",
            Self::InvalidEnvFile => "usage.invalid_env_file",
            Self::MissingEnvFile => "usage.missing_env_file",
            Self::EnvFileOutsideWorkspace => "usage.env_file_outside_workspace",
            Self::Dialect(hint) => hint.code(),
            Self::Spec(hint) => hint.code(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    #[must_use]
    pub fn error(kind: DiagnosticKind, span: Span, message: impl Into<String>) -> Self {
        Self {
            kind,
            severity: Severity::Error,
            message: message.into(),
            span,
        }
    }

    #[must_use]
    pub fn warning(kind: DiagnosticKind, span: Span, message: impl Into<String>) -> Self {
        Self {
            kind,
            severity: Severity::Warning,
            message: message.into(),
            span,
        }
    }
}
