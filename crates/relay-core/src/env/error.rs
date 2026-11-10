use std::fmt;
use std::path::PathBuf;

use crate::diagnostic::DiagnosticKind;

/// Env loading fails before any request is sent, so all variants are usage errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvError {
    UnknownEnvironment {
        name: String,
        available: Vec<String>,
    },
    MissingFile {
        path: PathBuf,
    },
    InvalidFile {
        path: PathBuf,
        message: String,
    },
    /// A discovered file that resolves outside the workspace, e.g. through a symlink.
    OutsideWorkspace {
        path: PathBuf,
    },
}

impl EnvError {
    #[must_use]
    pub fn kind(&self) -> DiagnosticKind {
        match self {
            Self::UnknownEnvironment { .. } => DiagnosticKind::UnknownEnvironment,
            Self::MissingFile { .. } => DiagnosticKind::MissingEnvFile,
            Self::InvalidFile { .. } => DiagnosticKind::InvalidEnvFile,
            Self::OutsideWorkspace { .. } => DiagnosticKind::EnvFileOutsideWorkspace,
        }
    }
}

impl fmt::Display for EnvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownEnvironment { name, available } if available.is_empty() => {
                write!(f, "unknown environment `{name}`: no environments defined")
            }
            Self::UnknownEnvironment { name, available } => write!(
                f,
                "unknown environment `{name}`, available: {}",
                available.join(", ")
            ),
            Self::MissingFile { path } => {
                write!(f, "env file {} does not exist", path.display())
            }
            Self::InvalidFile { path, message } => {
                write!(f, "invalid env file {}: {message}", path.display())
            }
            Self::OutsideWorkspace { path } => write!(
                f,
                "env file {} resolves outside the workspace; pass it with \
                 `--env-file` or `--private-env-file` to use it",
                path.display()
            ),
        }
    }
}

impl std::error::Error for EnvError {}
