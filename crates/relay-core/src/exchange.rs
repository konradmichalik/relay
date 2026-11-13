//! Data handed between the stages of a request: the resolver produces a
//! [`ResolvedRequest`], the engine turns it into a [`Response`], and the
//! script runtime reads both.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::engine::{MAX_BODY_BYTES, MAX_REDIRECTS, ProxyConfig};

/// A request with every variable substituted, ready to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRequest {
    pub method: String,
    /// Absolute URL exactly as it will be sent; the engine must not re-encode it.
    pub url: String,
    /// Header names and values in file order; repeated names stay separate entries.
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub options: RequestOptions,
}

/// Per-request behaviour: the run's network settings, overridden by the request's directives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestOptions {
    pub follow_redirects: bool,
    pub connection_timeout: Duration,
    pub read_timeout: Duration,
    /// Store `Set-Cookie` of this response in the run's jar; `# @no-cookie-jar` turns it off.
    /// Matching cookies are sent either way, as in `ijhttp` 2025.2.
    pub use_cookie_jar: bool,
    /// Redirects followed before `transport.too_many_redirects`.
    pub max_redirects: usize,
    /// Replaces the engine's proxy configuration (read from the environment) when set.
    pub proxy: Option<Arc<ProxyConfig>>,
    /// Response bodies above this fail with `transport.body_too_large`; [`MAX_BODY_BYTES`]
    /// by default, lower for downloads with a smaller cap of their own.
    pub max_body_bytes: usize,
}

impl Default for RequestOptions {
    /// Defaults as in the `IntelliJ` HTTP Client: redirects on, 60 s timeouts, cookie jar on;
    /// up to [`MAX_REDIRECTS`] redirects, the engine's proxy and [`MAX_BODY_BYTES`] per body.
    fn default() -> Self {
        Self {
            follow_redirects: true,
            connection_timeout: Duration::from_secs(60),
            read_timeout: Duration::from_secs(60),
            use_cookie_jar: true,
            max_redirects: MAX_REDIRECTS,
            proxy: None,
            max_body_bytes: MAX_BODY_BYTES,
        }
    }
}

/// What the server answered, with decoded body bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Header names lowercased, values in received order.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timings: Timings,
    /// Redirects followed before this response, in order; empty when there were none.
    pub redirects: Vec<Redirect>,
}

/// One redirect the engine followed: the URL that answered, its status and where it pointed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redirect {
    pub status: u16,
    /// The URL of the hop as sent.
    pub url: String,
    /// The absolute URL the `Location` header pointed to; the next hop's `url`. Empty in
    /// history entries stored before it was recorded.
    #[serde(default)]
    pub location: String,
}

impl Response {
    /// First value of a header, matched case-insensitively.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Phase durations; a phase that did not happen (reused connection, plain HTTP) is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timings {
    pub dns: Option<Duration>,
    pub connect: Option<Duration>,
    pub tls: Option<Duration>,
    pub first_byte: Option<Duration>,
    pub download: Option<Duration>,
    pub total: Duration,
}
