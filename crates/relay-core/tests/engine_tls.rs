mod engine_support;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use engine_support::{read_until_blank_line, request};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use relay_core::engine::{Engine, HttpEngine, Phase, ProxyConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

struct TestPki {
    ca: CertificateDer<'static>,
    server_cert: CertificateDer<'static>,
    server_key: PrivateKeyDer<'static>,
}

/// macOS rejects certificates valid for more than 825 days and requires the serverAuth EKU,
/// so the validity window is built around today instead of using rcgen's defaults.
fn validity(params: &mut CertificateParams) {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        / 86_400;
    let days = i64::try_from(days).expect("days");
    let (y, m, d) = civil_from_days(days - 1);
    params.not_before = rcgen::date_time_ymd(y, m, d);
    let (y, m, d) = civil_from_days(days + 30);
    params.not_after = rcgen::date_time_ymd(y, m, d);
}

/// Howard Hinnant's days-to-civil conversion.
fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        i32::try_from(year).expect("year"),
        u8::try_from(month).expect("month"),
        u8::try_from(day).expect("day"),
    )
}

fn pki() -> TestPki {
    let ca_key = KeyPair::generate().expect("ca key");
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).expect("ca params");
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "relay test root");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    validity(&mut ca_params);
    let ca_cert = ca_params.self_signed(&ca_key).expect("ca cert");
    let issuer = Issuer::new(ca_params, ca_key);

    let server_key = KeyPair::generate().expect("server key");
    let mut server_params =
        CertificateParams::new(vec!["127.0.0.1".to_owned(), "localhost".to_owned()])
            .expect("server params");
    server_params
        .distinguished_name
        .push(DnType::CommonName, "127.0.0.1");
    server_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    server_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    validity(&mut server_params);
    let server_cert = server_params
        .signed_by(&server_key, &issuer)
        .expect("server cert");
    TestPki {
        ca: ca_cert.der().clone(),
        server_cert: server_cert.der().clone(),
        server_key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(server_key.serialize_der())),
    }
}

async fn tls_server(pki: &TestPki) -> String {
    tls_server_answering(
        pki,
        "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nsecure",
    )
    .await
}

async fn tls_server_answering(pki: &TestPki, answer: &'static str) -> String {
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![pki.server_cert.clone()], pki.server_key.clone_key())
        .expect("server config");
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.expect("accept");
            let Ok(mut tls) = acceptor.accept(stream).await else {
                continue;
            };
            read_until_blank_line(&mut tls).await;
            tls.write_all(answer.as_bytes()).await.expect("write");
            let _ = tls.shutdown().await;
        }
    });
    format!("https://{addr}")
}

#[tokio::test]
async fn trusts_server_signed_by_extra_root() {
    let pki = pki();
    let base = tls_server(&pki).await;
    let engine = HttpEngine::with_extra_roots(vec![pki.ca.clone()])
        .expect("engine")
        .with_proxy(ProxyConfig::none());
    let response = engine
        .send(&request("GET", &format!("{base}/tls")))
        .await
        .expect("response");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"secure");
    assert!(response.timings.tls.is_some());
}

#[tokio::test]
async fn rejects_server_from_unknown_root() {
    let pki = pki();
    let base = tls_server(&pki).await;
    let engine = HttpEngine::new()
        .expect("engine")
        .with_proxy(ProxyConfig::none());
    let error = engine
        .send(&request("GET", &format!("{base}/tls")))
        .await
        .expect_err("untrusted");
    assert_eq!(error.kind.code(), "transport.tls_untrusted");
    assert_eq!(error.phase, Some(Phase::Tls));
}

#[tokio::test]
async fn refuses_a_redirect_from_https_to_plain_http() {
    let pki = pki();
    let base = tls_server_answering(
        &pki,
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    )
    .await;
    let engine = HttpEngine::with_extra_roots(vec![pki.ca.clone()])
        .expect("engine")
        .with_proxy(ProxyConfig::none());
    let mut req = request("POST", &format!("{base}/login"));
    req.headers = vec![("X-Api-Key".into(), "secret".into())];
    req.body = Some(b"{}".to_vec());
    let error = engine.send(&req).await.expect_err("downgrade");
    assert_eq!(error.kind.code(), "transport.insecure_redirect");
    assert!(error.message.contains("@no-redirect"), "{}", error.message);
}

/// A proxy that accepts one `CONNECT`, hands back its head and then relays bytes to `upstream`.
async fn connect_proxy(upstream: String) -> (String, tokio::task::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await.expect("accept");
        let head = read_until_blank_line(&mut client).await;
        let mut server = tokio::net::TcpStream::connect(upstream)
            .await
            .expect("upstream");
        client
            .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
            .await
            .expect("write");
        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
        head
    });
    (format!("http://{addr}"), handle)
}

#[tokio::test]
async fn https_goes_through_a_connect_tunnel() {
    let pki = pki();
    let base = tls_server(&pki).await;
    let upstream = base.trim_start_matches("https://").to_owned();
    let port = upstream.rsplit_once(':').expect("port").1.to_owned();
    let (proxy, received) = connect_proxy(upstream).await;
    let config = ProxyConfig::from_vars(|name| (name == "HTTPS_PROXY").then(|| proxy.clone()))
        .expect("proxy config");
    let engine = HttpEngine::with_extra_roots(vec![pki.ca.clone()])
        .expect("engine")
        .with_proxy(config);

    let response = engine
        .send(&request("GET", &format!("https://localhost:{port}/tls")))
        .await
        .expect("response");
    let head = String::from_utf8(received.await.expect("proxy")).expect("utf-8");

    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"secure");
    assert_eq!(
        head,
        format!("CONNECT localhost:{port} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n")
    );
}
