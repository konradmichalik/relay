//! Echo server for the relay conformance suite. The contract is `conformance/echo-server/README.md`.

mod admin;
mod control;
mod echo;
mod response;

use http_body_util::BodyExt;
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::net::TcpListener;

use response::{Body, text};

const RUN_HEADER: &str = "x-conformance-run";

/// In-memory recordings and globals, shared by all connections of one server.
#[derive(Clone, Default)]
pub struct State {
    inner: Arc<Mutex<Store>>,
    record_all: Option<Arc<str>>,
}

#[derive(Default)]
struct Store {
    runs: HashMap<String, Vec<Value>>,
    globals: HashMap<String, Value>,
}

impl State {
    /// Records every echoed request without an `X-Conformance-Run` header under `run`.
    #[must_use]
    pub fn recording_all(run: impl Into<String>) -> Self {
        Self {
            record_all: Some(Arc::from(run.into())),
            ..Self::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, Store> {
        // A panicking handler cannot leave the maps half-updated, so a poisoned lock is still usable.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Binds an ephemeral port on `127.0.0.1`, serves on it in the background and returns the address.
pub async fn spawn(state: State) -> io::Result<SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(serve(listener, state));
    Ok(addr)
}

/// Accepts connections until the listener fails and answers them according to the contract.
pub async fn serve(listener: TcpListener, state: State) -> io::Result<()> {
    loop {
        let (stream, _) = listener.accept().await?;
        let state = state.clone();
        tokio::spawn(async move {
            let service = service_fn(move |req| handle(req, state.clone()));
            // A client that hangs up mid-request is not a server error worth reporting.
            let _ = http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

async fn handle(req: Request<Incoming>, state: State) -> Result<Response<Body>, Infallible> {
    let (parts, body) = req.into_parts();
    let Ok(collected) = body.collect().await else {
        return Ok(text(StatusCode::BAD_REQUEST, "could not read request body"));
    };
    let body = collected.to_bytes();
    if parts.uri.path().starts_with("/__") {
        return Ok(admin::handle(
            &parts.method,
            parts.uri.path(),
            &body,
            &state,
        ));
    }
    Ok(echo_request(&parts, &body, &state).await)
}

async fn echo_request(
    parts: &hyper::http::request::Parts,
    body: &Bytes,
    state: &State,
) -> Response<Body> {
    let (query, control) = match control::split_query(parts.uri.query()) {
        Ok(split) => split,
        Err(message) => return text(StatusCode::BAD_REQUEST, &message),
    };
    let described = echo::describe(parts, query, body);
    let run = parts
        .headers
        .get(RUN_HEADER)
        .map(|run| String::from_utf8_lossy(run.as_bytes()).into_owned())
        .or_else(|| state.record_all.as_deref().map(str::to_owned));
    if let Some(run) = run {
        state
            .lock()
            .runs
            .entry(run)
            .or_default()
            .push(described.clone());
    }
    if !control.delay.is_zero() {
        tokio::time::sleep(control.delay).await;
    }
    control.respond(&described)
}
