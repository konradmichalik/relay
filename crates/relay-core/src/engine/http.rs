use std::error::Error as StdError;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Body;
use hyper::header::PROXY_AUTHORIZATION;
use hyper::header::{ACCEPT, CONTENT_LENGTH, COOKIE, HOST, HeaderName, HeaderValue};
use hyper::{Method, Request, Uri};
use hyper_util::rt::TokioIo;
use rustls::ClientConfig;
use rustls::pki_types::CertificateDer;
use rustls_platform_verifier::Verifier;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;

use super::auth::{self, DigestCredentials};
use super::connect;
use super::cookies::CookieJar;
use super::error::{Phase, TransportError, TransportErrorKind};
use super::proxy::ProxyConfig;
use super::redirect::{self, Hop};
use super::target::{self, Scheme, Target};
use super::{Engine, PhaseSink, ResolvedRequest, Response};
use crate::exchange::{Redirect, RequestOptions, Timings};

/// Bodies are collected in memory; the cap keeps a broken or hostile server from exhausting it.
/// The default of [`RequestOptions::max_body_bytes`].
pub const MAX_BODY_BYTES: usize = 100 * 1024 * 1024;

/// HTTP/1.1 engine on hyper with platform TLS verification. Cheap to share; holds no connections.
#[derive(Clone)]
pub struct HttpEngine {
    tls: TlsConnector,
    proxy: ProxyConfig,
}

impl HttpEngine {
    /// An engine that trusts the platform trust store (macOS keychain incl. mkcert roots) and
    /// uses the proxies named in the environment.
    pub fn new() -> Result<Self, TransportError> {
        Self::with_extra_roots(Vec::new())
    }

    /// Replaces the proxy configuration read from the environment.
    #[must_use]
    pub fn with_proxy(self, proxy: ProxyConfig) -> Self {
        Self { proxy, ..self }
    }

    /// An engine that trusts `roots` in addition to the platform trust store and uses the
    /// proxies named in the environment.
    pub fn with_extra_roots(roots: Vec<CertificateDer<'static>>) -> Result<Self, TransportError> {
        let tls_error = |error: rustls::Error| {
            TransportError::new(
                TransportErrorKind::Tls,
                format!("TLS setup failed: {error}"),
            )
        };
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let verifier =
            Verifier::new_with_extra_roots(roots, provider.clone()).map_err(tls_error)?;
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(tls_error)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Self {
            tls: TlsConnector::from(Arc::new(config)),
            proxy: ProxyConfig::from_env()?,
        })
    }

    async fn send_following(
        &self,
        request: &ResolvedRequest,
        jar: &mut CookieJar,
        mut on_phase: impl FnMut(Phase) + Send,
    ) -> Result<Response, TransportError> {
        let started = Instant::now();
        let (headers, digest) = auth::prepare(&request.headers);
        let mut hop = Hop {
            method: request.method.clone(),
            url: request.url.clone(),
            headers,
            body: request.body.clone(),
        };
        let origin = target::parse(&hop.url)?;
        let mut redirects = Vec::new();
        loop {
            let target = target::parse(&hop.url)?;
            let digest = digest.as_ref().filter(|_| origin.same_origin(&target));
            let mut response = self
                .exchange_with_jar(&target, &hop, jar, request, &mut on_phase)
                .await?;
            if let Some(retry) =
                digest.and_then(|credentials| digest_retry(&hop, &target, credentials, &response))
            {
                response = self
                    .exchange_with_jar(&target, &retry, jar, request, &mut on_phase)
                    .await?;
            }
            let next = request
                .options
                .follow_redirects
                .then(|| redirect::next_hop(&hop, &target, &response))
                .flatten();
            let Some(next) = next else {
                response.timings.total = started.elapsed();
                response.redirects = redirects;
                return Ok(response);
            };
            refuse_downgrade(&target, &next)?;
            let limit = request.options.max_redirects;
            if redirects.len() >= limit {
                return Err(TransportError::new(
                    TransportErrorKind::TooManyRedirects,
                    format!("more than {limit} redirects, last to {}", next.url),
                ));
            }
            redirects.push(Redirect {
                status: response.status,
                url: std::mem::take(&mut hop.url),
                location: next.url.clone(),
            });
            hop = next;
        }
    }

    async fn exchange_with_jar(
        &self,
        target: &Target,
        hop: &Hop,
        jar: &mut CookieJar,
        request: &ResolvedRequest,
        on_phase: &mut (dyn FnMut(Phase) + Send),
    ) -> Result<Response, TransportError> {
        let cookie = jar.header(target, SystemTime::now());
        let response = self
            .exchange(target, hop, cookie.as_deref(), &request.options, on_phase)
            .await?;
        if request.options.use_cookie_jar {
            jar.store(target, &response, SystemTime::now());
        }
        Ok(response)
    }

    /// One request on a fresh connection. Timings cover this hop only; the caller sets the total.
    async fn exchange(
        &self,
        target: &Target,
        hop: &Hop,
        cookie: Option<&str>,
        options: &RequestOptions,
        on_phase: &mut (dyn FnMut(Phase) + Send),
    ) -> Result<Response, TransportError> {
        let proxy = options
            .proxy
            .as_deref()
            .unwrap_or(&self.proxy)
            .for_target(target);
        let mut request = build_request(target, hop, cookie)?;
        if let Some(proxy) = proxy.filter(|_| target.scheme == Scheme::Http) {
            *request.uri_mut() = absolute_form(target)?;
            if let Some(authorization) = &proxy.authorization {
                let value = HeaderValue::from_str(authorization).map_err(|_| {
                    TransportError::new(
                        TransportErrorKind::Proxy,
                        "invalid proxy credentials in the environment",
                    )
                })?;
                request
                    .headers_mut()
                    .entry(PROXY_AUTHORIZATION)
                    .or_insert(value);
            }
        }
        let opened = connect::open(
            target,
            proxy,
            &self.tls,
            options.connection_timeout,
            on_phase,
        )
        .await?;
        let (mut sender, connection) = hyper::client::conn::http1::Builder::new()
            .title_case_headers(true)
            .handshake::<_, Full<Bytes>>(TokioIo::new(opened.stream))
            .await
            .map_err(|error| TransportError::from_hyper(&error, Phase::Connect))?;
        let _driver = AbortOnDrop(tokio::spawn(connection));

        let limit = options.read_timeout;
        on_phase(Phase::FirstByte);
        let started = Instant::now();
        let response = read_phase(limit, Phase::FirstByte, sender.send_request(request)).await?;
        let first_byte = started.elapsed();

        let (parts, body) = response.into_parts();
        on_phase(Phase::Download);
        let started = Instant::now();
        let body = tokio::time::timeout(limit, collect_limited(body, options.max_body_bytes))
            .await
            .map_err(|_| TransportError::timeout(Phase::Download, limit))??;
        let download = started.elapsed();

        Ok(Response {
            status: parts.status.as_u16(),
            headers: parts
                .headers
                .iter()
                .map(|(name, value)| {
                    let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
                    (name.as_str().to_owned(), value)
                })
                .collect(),
            // Takes over the buffer of a collected body instead of copying it.
            body: body.into(),
            timings: Timings {
                dns: Some(opened.dns),
                connect: Some(opened.connect),
                tls: opened.tls,
                first_byte: Some(first_byte),
                download: Some(download),
                total: Duration::ZERO,
            },
            redirects: Vec::new(),
        })
    }
}

impl Engine for HttpEngine {
    async fn send(&self, request: &ResolvedRequest) -> Result<Response, TransportError> {
        self.send_following(request, &mut CookieJar::new(), |_| {})
            .await
    }

    fn send_with_jar(
        &self,
        request: &ResolvedRequest,
        jar: &mut CookieJar,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send {
        self.send_following(request, jar, |_| {})
    }

    fn send_observed(
        &self,
        request: &ResolvedRequest,
        jar: &mut CookieJar,
        on_phase: PhaseSink<'_>,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send {
        self.send_following(request, jar, on_phase)
    }
}

/// The same hop with an answer to the Digest challenge in `response`, if it has one.
fn digest_retry(
    hop: &Hop,
    target: &Target,
    credentials: &DigestCredentials,
    response: &Response,
) -> Option<Hop> {
    let challenge = auth::challenge(response)?;
    let uri = target
        .uri
        .path_and_query()
        .map_or("/", |path| path.as_str());
    let value = auth::authorization(credentials, &challenge, &hop.method, uri, &auth::cnonce());
    let mut retry = hop.clone();
    retry.headers.push(("Authorization".to_owned(), value));
    Some(retry)
}

/// A proxy needs the whole URL as request target; scheme and authority are written as given.
fn absolute_form(target: &Target) -> Result<Uri, TransportError> {
    let path = target
        .uri
        .path_and_query()
        .map_or("/", |path| path.as_str());
    Uri::try_from(format!("http://{}{path}", target.authority)).map_err(|_| {
        TransportError::new(TransportErrorKind::InvalidUrl, "invalid URL: invalid host")
    })
}

/// The connection task only lives as long as the exchange; a timeout must not leave it running.
struct AbortOnDrop(JoinHandle<Result<(), hyper::Error>>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn read_phase<T>(
    limit: Duration,
    phase: Phase,
    work: impl Future<Output = Result<T, hyper::Error>>,
) -> Result<T, TransportError> {
    tokio::time::timeout(limit, work)
        .await
        .map_err(|_| TransportError::timeout(phase, limit))?
        .map_err(|error| TransportError::from_hyper(&error, phase))
}

async fn collect_limited<B>(body: B, max: usize) -> Result<Bytes, TransportError>
where
    B: Body,
    B::Error: Into<Box<dyn StdError + Send + Sync>>,
{
    let too_large = || {
        TransportError::new(
            TransportErrorKind::BodyTooLarge,
            format!("response body exceeds {max} bytes"),
        )
        .in_phase(Phase::Download)
    };
    // A declared length above the cap fails before anything is downloaded.
    if usize::try_from(body.size_hint().lower()).map_or(true, |lower| lower > max) {
        return Err(too_large());
    }
    match Limited::new(body, max).collect().await {
        Ok(collected) => Ok(collected.to_bytes()),
        Err(error) if error.is::<LengthLimitError>() => Err(too_large()),
        Err(error) => Err(match error.downcast::<hyper::Error>() {
            Ok(error) => TransportError::from_hyper(&error, Phase::Download),
            Err(other) => TransportError::new(TransportErrorKind::Io, other.to_string())
                .in_phase(Phase::Download),
        }),
    }
}

/// `cookie` comes from the jar; it is appended to the request's own `Cookie` header, if any.
fn build_request(
    target: &Target,
    hop: &Hop,
    cookie: Option<&str>,
) -> Result<Request<Full<Bytes>>, TransportError> {
    let invalid =
        |message: String| TransportError::new(TransportErrorKind::InvalidRequest, message);
    let body = hop.body.clone().unwrap_or_default();
    let body_length = body.len();
    let mut request = Request::new(Full::new(Bytes::from(body)));
    *request.method_mut() = Method::from_bytes(hop.method.as_bytes())
        .map_err(|_| invalid(format!("invalid method: {}", hop.method)))?;
    *request.uri_mut() = target.uri.clone();

    let has = |name: &HeaderName| hop.headers.iter().any(|(given, _)| name == given.as_str());
    let headers = request.headers_mut();
    if !has(&HOST) {
        let host = HeaderValue::from_str(&target.authority)
            .map_err(|_| invalid("invalid host in the URL".to_owned()))?;
        headers.append(HOST, host);
    }
    let mut jar_cookie = cookie;
    for (name, value) in &hop.headers {
        let header_name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| invalid(format!("invalid header name: {name}")))?;
        let merged = match jar_cookie {
            Some(cookie) if header_name == COOKIE => {
                jar_cookie = None;
                format!("{value}; {cookie}")
            }
            _ => value.clone(),
        };
        let header_value = HeaderValue::from_bytes(merged.as_bytes())
            .map_err(|_| invalid(invalid_value_message(name, value)))?;
        headers.append(header_name, header_value);
    }
    if let Some(cookie) = jar_cookie {
        let value = HeaderValue::from_str(cookie)
            .map_err(|_| invalid("invalid cookie from the cookie jar".to_owned()))?;
        headers.append(COOKIE, value);
    }
    // ijhttp sends this default; servers that negotiate content depend on it.
    if !has(&ACCEPT) {
        headers.append(ACCEPT, HeaderValue::from_static("*/*"));
    }
    if hop.body.is_some() && !has(&CONTENT_LENGTH) {
        headers.append(CONTENT_LENGTH, HeaderValue::from(body_length));
    }
    Ok(request)
}

/// Values may come from private env files, so the message points at the byte instead of
/// quoting the value.
fn invalid_value_message(name: &str, value: &str) -> String {
    let position = value
        .bytes()
        .position(|byte| (byte < b' ' && byte != b'\t') || byte == 0x7f);
    match position {
        Some(index) => {
            format!("invalid value for header {name}: control character at byte {index}")
        }
        None => format!("invalid value for header {name}"),
    }
}

/// Headers and body sent over TLS must not continue in plain text (concept §12).
fn refuse_downgrade(current: &Target, next: &redirect::Hop) -> Result<(), TransportError> {
    let downgrade = current.scheme == Scheme::Https
        && target::parse(&next.url).is_ok_and(|n| n.scheme == Scheme::Http);
    if downgrade {
        return Err(TransportError::new(
            TransportErrorKind::InsecureRedirect,
            "redirect from https to http refused; add `# @no-redirect` to inspect it".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn body_streaming_past_the_cap_is_body_too_large() {
        // `map_frame` hides the exact size, so only the streaming check can catch it.
        let body = Full::new(Bytes::from_static(b"0123456789")).map_frame(|frame| frame);
        let error = collect_limited(body, 4).await.expect_err("too large");
        assert_eq!(error.kind, TransportErrorKind::BodyTooLarge);
        assert_eq!(error.phase, Some(Phase::Download));
    }

    #[tokio::test]
    async fn body_within_the_cap_is_collected() {
        let body = Full::new(Bytes::from_static(b"0123")).map_frame(|frame| frame);
        let collected = collect_limited(body, 4).await.expect("collected");
        assert_eq!(collected.as_ref(), b"0123");
    }
}
