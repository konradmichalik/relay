use std::error::Error as StdError;
use std::fmt;
use std::io;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Stable transport error identifiers. The `transport.` prefix maps to exit code 2
/// (`docs/implementation.md` §9), so codes never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransportErrorKind {
    Dns,
    Refused,
    TlsUntrusted,
    Tls,
    Timeout,
    InvalidUrl,
    InvalidRequest,
    TooManyRedirects,
    BodyTooLarge,
    InsecureRedirect,
    Proxy,
    Io,
}

impl TransportErrorKind {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Dns => "transport.dns",
            Self::Refused => "transport.refused",
            Self::TlsUntrusted => "transport.tls_untrusted",
            Self::Tls => "transport.tls",
            Self::Timeout => "transport.timeout",
            Self::InvalidUrl => "transport.invalid_url",
            Self::InvalidRequest => "transport.invalid_request",
            Self::TooManyRedirects => "transport.too_many_redirects",
            Self::BodyTooLarge => "transport.body_too_large",
            Self::InsecureRedirect => "transport.insecure_redirect",
            Self::Proxy => "transport.proxy",
            Self::Io => "transport.io",
        }
    }
}

/// A phase of a request on the wire: the one a failed request was in, so a timeout can say what
/// hung, and the one a running request just entered. Serialized as [`Phase::name`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Dns,
    Connect,
    Tls,
    FirstByte,
    Download,
}

impl Phase {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Dns => "dns",
            Self::Connect => "connect",
            Self::Tls => "tls",
            Self::FirstByte => "first_byte",
            Self::Download => "download",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    pub kind: TransportErrorKind,
    pub message: String,
    /// `None` for errors found before anything was sent (invalid URL or header).
    pub phase: Option<Phase>,
}

impl TransportError {
    pub(crate) fn new(kind: TransportErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            phase: None,
        }
    }

    pub(crate) fn in_phase(mut self, phase: Phase) -> Self {
        self.phase = Some(phase);
        self
    }

    pub(crate) fn timeout(phase: Phase, limit: Duration) -> Self {
        let message = format!(
            "no progress within {} ms ({})",
            limit.as_millis(),
            phase.name()
        );
        Self::new(TransportErrorKind::Timeout, message).in_phase(phase)
    }

    pub(crate) fn from_io(error: &io::Error, phase: Phase) -> Self {
        let kind = match error.kind() {
            io::ErrorKind::ConnectionRefused => TransportErrorKind::Refused,
            io::ErrorKind::TimedOut => TransportErrorKind::Timeout,
            _ => TransportErrorKind::Io,
        };
        Self::new(kind, error.to_string()).in_phase(phase)
    }

    /// tokio-rustls wraps handshake failures in `io::Error`; the inner rustls error tells an
    /// untrusted certificate apart from other TLS failures.
    pub(crate) fn from_tls(error: &io::Error) -> Self {
        let rustls_error = error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>());
        match rustls_error {
            Some(rustls::Error::InvalidCertificate(reason)) => Self::new(
                TransportErrorKind::TlsUntrusted,
                format!("server certificate not trusted: {reason:?}"),
            ),
            Some(other) => Self::new(TransportErrorKind::Tls, other.to_string()),
            None => Self::new(TransportErrorKind::Tls, error.to_string()),
        }
        .in_phase(Phase::Tls)
    }

    pub(crate) fn from_hyper(error: &hyper::Error, phase: Phase) -> Self {
        let mut source: Option<&(dyn StdError + 'static)> = error.source();
        while let Some(inner) = source {
            if let Some(io_error) = inner.downcast_ref::<io::Error>() {
                return Self::from_io(io_error, phase);
            }
            source = inner.source();
        }
        Self::new(TransportErrorKind::Io, error.to_string()).in_phase(phase)
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.code(), self.message)
    }
}

impl StdError for TransportError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_serialize_as_their_names() {
        for phase in [
            Phase::Dns,
            Phase::Connect,
            Phase::Tls,
            Phase::FirstByte,
            Phase::Download,
        ] {
            let json = serde_json::to_value(phase).expect("json");
            assert_eq!(json, phase.name());
            assert_eq!(serde_json::from_value::<Phase>(json).expect("back"), phase);
        }
    }
}
