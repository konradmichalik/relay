use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;

use super::error::{Phase, TransportError, TransportErrorKind};
use super::proxy::{self, Proxy};
use super::target::{Scheme, Target};

/// A proxy answer to `CONNECT` larger than this is refused.
const MAX_CONNECT_RESPONSE: usize = 16 * 1024;

pub(crate) trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub(crate) struct Connection {
    pub stream: Box<dyn Stream>,
    pub dns: Duration,
    pub connect: Duration,
    pub tls: Option<Duration>,
}

/// Resolves, connects (to `proxy` if given, opening a `CONNECT` tunnel for https) and, for
/// https, runs the TLS handshake, all within one connection timeout. Each phase is reported to
/// `on_phase` as it starts.
pub(crate) async fn open(
    target: &Target,
    proxy: Option<&Proxy>,
    tls: &TlsConnector,
    limit: Duration,
    on_phase: &mut (dyn FnMut(Phase) + Send),
) -> Result<Connection, TransportError> {
    // A limit too large for the clock means no deadline at all.
    let deadline = Instant::now().checked_add(limit);
    let (host, port) = proxy.map_or((target.host.as_str(), target.port), |proxy| {
        (proxy.host.as_str(), proxy.port)
    });
    on_phase(Phase::Dns);
    let started = Instant::now();
    let addresses = within(deadline, limit, Phase::Dns, lookup(host, port)).await?;
    let dns = started.elapsed();

    on_phase(Phase::Connect);
    let started = Instant::now();
    let mut tcp = within(deadline, limit, Phase::Connect, connect_any(&addresses)).await?;
    // Small request heads should leave immediately instead of waiting for Nagle's algorithm.
    let _ = tcp.set_nodelay(true);
    if let Some(proxy) = proxy.filter(|_| target.scheme == Scheme::Https) {
        within(
            deadline,
            limit,
            Phase::Connect,
            tunnel(&mut tcp, target, proxy),
        )
        .await?;
    }
    let connect = started.elapsed();

    if target.scheme == Scheme::Http {
        return Ok(Connection {
            stream: Box::new(tcp),
            dns,
            connect,
            tls: None,
        });
    }
    on_phase(Phase::Tls);
    let started = Instant::now();
    let stream = within(deadline, limit, Phase::Tls, handshake(target, tls, tcp)).await?;
    Ok(Connection {
        stream: Box::new(stream),
        dns,
        connect,
        tls: Some(started.elapsed()),
    })
}

async fn within<T>(
    deadline: Option<Instant>,
    limit: Duration,
    phase: Phase,
    work: impl Future<Output = Result<T, TransportError>>,
) -> Result<T, TransportError> {
    let Some(deadline) = deadline else {
        return work.await;
    };
    tokio::time::timeout_at(deadline, work)
        .await
        .map_err(|_| TransportError::timeout(phase, limit))?
}

async fn lookup(host: &str, port: u16) -> Result<Vec<SocketAddr>, TransportError> {
    let dns_error = |message: String| {
        TransportError::new(TransportErrorKind::Dns, message).in_phase(Phase::Dns)
    };
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|error| dns_error(format!("{host}: {error}")))?
        .collect();
    if addresses.is_empty() {
        return Err(dns_error(format!("{host}: no addresses")));
    }
    Ok(addresses)
}

/// Asks the proxy for a tunnel and reads its answer head byte by byte, so no byte of the TLS
/// handshake that follows is consumed.
async fn tunnel(tcp: &mut TcpStream, target: &Target, proxy: &Proxy) -> Result<(), TransportError> {
    let io_error = |error: io::Error| TransportError::from_io(&error, Phase::Connect);
    tcp.write_all(proxy::connect_head(target, proxy).as_bytes())
        .await
        .map_err(io_error)?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() == MAX_CONNECT_RESPONSE {
            return Err(proxy_error("proxy answer to CONNECT is too large"));
        }
        let mut byte = [0u8; 1];
        if tcp.read(&mut byte).await.map_err(io_error)? == 0 {
            return Err(proxy_error("proxy closed the connection during CONNECT"));
        }
        head.push(byte[0]);
    }
    let status = String::from_utf8_lossy(&head)
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1).map(str::to_owned))
        .unwrap_or_default();
    if status.starts_with('2') && status.len() == 3 {
        return Ok(());
    }
    Err(proxy_error(&format!(
        "proxy refused CONNECT to {}:{} with status {status}",
        target.host, target.port
    )))
}

fn proxy_error(message: &str) -> TransportError {
    TransportError::new(TransportErrorKind::Proxy, message).in_phase(Phase::Connect)
}

/// Tries every resolved address in order, so `localhost` works whether the server listens on
/// IPv4 or IPv6.
async fn connect_any(addresses: &[SocketAddr]) -> Result<TcpStream, TransportError> {
    let mut last_error = io::Error::new(io::ErrorKind::NotFound, "no address to connect to");
    for address in addresses {
        match TcpStream::connect(address).await {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }
    Err(TransportError::from_io(&last_error, Phase::Connect))
}

async fn handshake(
    target: &Target,
    tls: &TlsConnector,
    tcp: TcpStream,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, TransportError> {
    let name = ServerName::try_from(target.host.clone()).map_err(|_| {
        TransportError::new(
            TransportErrorKind::InvalidUrl,
            format!("not a valid TLS server name: {}", target.host),
        )
    })?;
    tls.connect(name, tcp)
        .await
        .map_err(|error| TransportError::from_tls(&error))
}
