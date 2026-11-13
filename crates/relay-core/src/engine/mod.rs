//! Sends a [`ResolvedRequest`] over the network and returns the [`Response`] with phase timings.
//!
//! [`HttpEngine`] talks to hyper's connection API directly with its own connector (tokio
//! `TcpStream`, then `tokio-rustls`), so DNS, connect, TLS, first byte and download can be
//! measured, and the request target is sent exactly as the resolver produced it.
//!
//! Behaviour in M0:
//! - HTTP/1.1 only; ALPN offers `http/1.1`. Every request opens a new connection.
//! - Header names are written in title case (`X-Api-Key`), because hyper keeps the original case
//!   only through a private extension. Distinct names keep the given order; repeated names are
//!   written together at the position of their first occurrence.
//! - `Host` comes first and is taken from the URL unless the request has its own.
//! - Redirects (301, 302, 303, 307, 308) are followed up to `max_redirects` times
//!   ([`MAX_REDIRECTS`] by default);
//!   `Authorization`, `Proxy-Authorization` and `Cookie` are dropped when a redirect leaves the
//!   origin.
//! - Cookies: [`Engine::send_with_jar`] reads from and stores into a [`CookieJar`] on every hop;
//!   [`Engine::send`] uses a fresh jar per call, so only redirect hops share cookies.
//! - TLS is verified against the platform trust store; there is deliberately no way to turn
//!   verification off.
//! - `Authorization: Basic user password` is encoded and `Digest user password` answers a Digest
//!   challenge (`auth.rs`).
//! - Proxies come from the environment (`proxy.rs`), read once when the engine is built; a
//!   request's `options.proxy` replaces them (`--proxy`, `--no-proxy`, the app's settings).
//! - [`Engine::send_observed`] reports each [`Phase`] a hop enters (DNS, connect, TLS, waiting
//!   for the first byte, download), again for every redirect hop; the response lists the
//!   redirects it followed.
//!
//! Not in M0: gzip/br decoding, response redirect to
//! a file (`>>`), streaming of large bodies (bodies are collected in memory, up to 100 MiB), HTTP/2, connection
//! reuse, cancellation.

mod auth;
mod connect;
mod cookies;
mod error;
mod http;
mod proxy;
mod redirect;
mod target;

pub use cookies::CookieJar;
pub use error::{Phase, TransportError, TransportErrorKind};
pub use http::{HttpEngine, MAX_BODY_BYTES};
pub use proxy::ProxyConfig;
pub use redirect::MAX_REDIRECTS;

use crate::exchange::{ResolvedRequest, Response};

/// Receives each [`Phase`] a request enters, in order; `Send` so the send future can move
/// between threads.
pub type PhaseSink<'a> = &'a mut (dyn FnMut(Phase) + Send);

/// Turns resolved requests into responses; the seam where the runner and the GUI plug in an
/// engine and tests could plug in a fake.
pub trait Engine {
    fn send(
        &self,
        request: &ResolvedRequest,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send;

    /// Like [`Self::send`], with cookies from `jar`; `Set-Cookie` of every hop goes into `jar`
    /// unless the request turns the jar off.
    fn send_with_jar(
        &self,
        request: &ResolvedRequest,
        jar: &mut CookieJar,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send;

    /// Like [`Self::send_with_jar`], reporting each phase the request enters to `on_phase`.
    /// Engines that cannot observe phases report none.
    fn send_observed(
        &self,
        request: &ResolvedRequest,
        jar: &mut CookieJar,
        on_phase: PhaseSink<'_>,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send {
        let _ = on_phase;
        self.send_with_jar(request, jar)
    }
}
