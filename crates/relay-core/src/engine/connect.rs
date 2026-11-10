use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;

use super::error::{Phase, TransportError, TransportErrorKind};
use super::target::{Scheme, Target};

pub(crate) trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub(crate) struct Connection {
    pub stream: Box<dyn Stream>,
    pub dns: Duration,
    pub connect: Duration,
    pub tls: Option<Duration>,
}

/// Resolves, connects and, for https, runs the TLS handshake, all within one connection timeout.
pub(crate) async fn open(
    target: &Target,
    tls: &TlsConnector,
    limit: Duration,
) -> Result<Connection, TransportError> {
    // A limit too large for the clock means no deadline at all.
    let deadline = Instant::now().checked_add(limit);
    let started = Instant::now();
    let addresses = within(deadline, limit, Phase::Dns, lookup(target)).await?;
    let dns = started.elapsed();

    let started = Instant::now();
    let tcp = within(deadline, limit, Phase::Connect, connect_any(&addresses)).await?;
    let connect = started.elapsed();
    // Small request heads should leave immediately instead of waiting for Nagle's algorithm.
    let _ = tcp.set_nodelay(true);

    if target.scheme == Scheme::Http {
        return Ok(Connection {
            stream: Box::new(tcp),
            dns,
            connect,
            tls: None,
        });
    }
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

async fn lookup(target: &Target) -> Result<Vec<SocketAddr>, TransportError> {
    let dns_error = |message: String| {
        TransportError::new(TransportErrorKind::Dns, message).in_phase(Phase::Dns)
    };
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((target.host.as_str(), target.port))
        .await
        .map_err(|error| dns_error(format!("{}: {error}", target.host)))?
        .collect();
    if addresses.is_empty() {
        return Err(dns_error(format!("{}: no addresses", target.host)));
    }
    Ok(addresses)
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
