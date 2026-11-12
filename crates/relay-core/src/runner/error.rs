use std::path::PathBuf;

use super::select::SelectError;
use crate::env::EnvError;

/// A problem that ends the run before or between requests.
#[derive(Debug)]
pub enum RunError {
    Env(EnvError),
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The TLS stack or the async runtime could not be set up.
    Setup(String),
    /// The given paths contain no request at all.
    NoRequests {
        paths: Vec<PathBuf>,
    },
    /// A restricted run names result ids the plan does not contain.
    UnknownRequests {
        ids: Vec<String>,
    },
    /// A single-request run names no request or several of its file.
    Select {
        path: PathBuf,
        error: SelectError,
    },
    /// Writing requests against a production environment were not confirmed.
    ProductionConfirmationRequired {
        environment: String,
        /// Writing methods in run order, repeated per request.
        methods: Vec<String>,
        /// The user was asked and declined, as opposed to no way to ask.
        declined: bool,
    },
}

impl RunError {
    /// Stable code; the prefix decides the exit code.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Env(error) => error.kind().code(),
            Self::Read { .. } => "usage.unreadable_file",
            Self::Setup(_) => "transport.setup",
            Self::NoRequests { .. } => "usage.no_requests",
            Self::UnknownRequests { .. } => "usage.unknown_request",
            Self::Select { error, .. } => error.kind,
            Self::ProductionConfirmationRequired { .. } => "usage.production_confirmation_required",
        }
    }
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Env(error) => write!(f, "{error}"),
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::Setup(message) => write!(f, "setup failed: {message}"),
            Self::NoRequests { paths } => {
                let paths: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
                write!(f, "no requests found in {}", paths.join(", "))
            }
            Self::UnknownRequests { ids } => {
                write!(
                    f,
                    "no such request in the planned files: {}",
                    ids.join(", ")
                )
            }
            Self::Select { path, error } => write!(f, "{}: {error}", path.display()),
            Self::ProductionConfirmationRequired {
                environment,
                methods,
                declined,
            } => {
                let what = writing_summary(methods);
                if *declined {
                    write!(
                        f,
                        "not confirmed; {what} to production environment \"{environment}\" were not sent"
                    )
                } else {
                    write!(
                        f,
                        "{what} to production environment \"{environment}\" need confirmation; pass --yes to send them"
                    )
                }
            }
        }
    }
}

impl std::error::Error for RunError {}

/// `2 writing requests (POST, DELETE)`: the count and each method once, in run order.
#[must_use]
pub fn writing_summary(methods: &[String]) -> String {
    let mut distinct: Vec<&str> = Vec::new();
    for method in methods {
        if !distinct.contains(&method.as_str()) {
            distinct.push(method);
        }
    }
    let noun = if methods.len() == 1 {
        "writing request"
    } else {
        "writing requests"
    };
    format!("{} {noun} ({})", methods.len(), distinct.join(", "))
}
