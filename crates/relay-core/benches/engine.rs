//! One request against the in-process echo server: `HttpEngine` vs. a raw hyper round trip.
//! Both open a new connection per request, as the engine does. Every connection leaves a
//! client port in `TIME_WAIT`, so the measurement is kept short: macOS has about 16,000
//! ephemeral ports, and a 5 s run at ~100 µs per request would use them all.

use std::hint::black_box;
use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use criterion::{Criterion, criterion_group, criterion_main};
use http_body_util::{BodyExt, Empty};
use hyper_util::rt::TokioIo;
use relay_core::engine::{Engine, HttpEngine, ProxyConfig};
use relay_core::{RequestOptions, ResolvedRequest};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;

const PATH: &str = "/catalog/books?limit=2";

fn runtime() -> Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

async fn raw_round_trip(addr: SocketAddr) -> Bytes {
    let stream = TcpStream::connect(addr).await.expect("connect");
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake::<_, Empty<Bytes>>(TokioIo::new(stream))
            .await
            .expect("handshake");
    tokio::spawn(connection);
    let request = hyper::Request::get(PATH)
        .header(hyper::header::HOST, addr.to_string())
        .header(hyper::header::ACCEPT, "*/*")
        .body(Empty::new())
        .expect("request");
    let response = sender.send_request(request).await.expect("response");
    assert_eq!(response.status(), 200);
    response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes()
}

fn bench_request(c: &mut Criterion) {
    let rt = runtime();
    let addr = rt
        .block_on(relay_echo_server::spawn(relay_echo_server::State::default()))
        .expect("echo server");
    let engine = HttpEngine::new()
        .expect("engine")
        .with_proxy(ProxyConfig::none());
    let request = ResolvedRequest {
        method: "GET".to_owned(),
        url: format!("http://{addr}{PATH}"),
        headers: Vec::new(),
        body: None,
        options: RequestOptions::default(),
    };
    assert_eq!(
        rt.block_on(engine.send(&request)).expect("send").status,
        200
    );

    let mut group = c.benchmark_group("request/echo");
    group
        .sample_size(20)
        .warm_up_time(Duration::from_millis(200))
        .measurement_time(Duration::from_millis(600));
    group.bench_function("http_engine", |b| {
        b.iter(|| rt.block_on(engine.send(black_box(&request))).expect("send"));
    });
    // Let the ports of the first function leave TIME_WAIT (2 MSL, 30 s on macOS).
    std::thread::sleep(Duration::from_secs(30));
    group.bench_function("raw_hyper", |b| {
        b.iter(|| rt.block_on(raw_round_trip(black_box(addr))));
    });
    group.finish();
}

criterion_group!(benches, bench_request);
criterion_main!(benches);
