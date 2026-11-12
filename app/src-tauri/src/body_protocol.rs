//! The `relay-body` URI scheme: response bodies for the view, so they never travel through the
//! event channel as JSON. The webview reaches it as `relay-body://localhost/<path>` on macOS and
//! Linux and as `http://relay-body.localhost/<path>` on Windows (`convertFileSrc`), where `<path>`
//! is one percent-encoded segment:
//!
//! - `run/<runId>/<requestId>`: a body of this window's runs, from memory ([`crate::body_store`])
//! - `history/<entryId>/<historyKey>`: a stored history body
//!
//! The id that may contain `/` and `#` comes last.

use std::borrow::Cow;

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::body_store::Body;
use crate::state::{AppState, lock};

pub const SCHEME: &str = "relay-body";

#[derive(Debug, PartialEq, Eq)]
pub enum BodyRef {
    Run { run_id: String, request_id: String },
    History { entry_id: String, key: String },
}

/// Parses the URI path (`/` plus one percent-encoded segment).
pub fn parse(path: &str) -> Option<BodyRef> {
    let decoded = percent_decode(path.trim_start_matches('/'))?;
    let (kind, rest) = decoded.split_once('/')?;
    let (first, second) = rest.split_once('/')?;
    if first.is_empty() || second.is_empty() {
        return None;
    }
    match kind {
        "run" => Some(BodyRef::Run {
            run_id: first.to_owned(),
            request_id: second.to_owned(),
        }),
        "history" => Some(BodyRef::History {
            entry_id: first.to_owned(),
            key: second.to_owned(),
        }),
        _ => None,
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Registered with `register_asynchronous_uri_scheme_protocol`; history reads leave the main thread.
// Tauri fixes the signature, so the arguments are taken by value.
#[allow(clippy::needless_pass_by_value)]
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    let path = request.uri().path().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let body =
            parse(&path).and_then(|reference| lookup(app.state::<AppState>().inner(), reference));
        responder.respond(response(body));
    });
}

/// The stored body `reference` names, as served; also used to save a body to a file.
pub fn lookup(state: &AppState, reference: BodyRef) -> Option<Body> {
    match reference {
        BodyRef::Run { run_id, request_id } => {
            lock(&state.bodies).get(&run_id, &request_id).cloned()
        }
        BodyRef::History { entry_id, key } => {
            let history = &state.workspace()?.history;
            let entry = history
                .list(&key)
                .ok()?
                .into_iter()
                .find(|listed| listed.entry.id == entry_id)?
                .entry;
            let bytes = history.body(&key, &entry_id).ok()??;
            let content_type = entry
                .headers
                .into_iter()
                .find(|(name, _)| name == "content-type")
                .map(|(_, value)| value);
            Some(Body {
                content_type,
                bytes,
            })
        }
    }
}

fn response(body: Option<Body>) -> Response<Cow<'static, [u8]>> {
    let builder = Response::builder()
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        // A body opened as a document must not run its scripts or load anything.
        .header(
            header::CONTENT_SECURITY_POLICY,
            "sandbox; default-src 'none'",
        );
    let result = match body {
        Some(body) => builder
            .status(StatusCode::OK)
            .header(
                header::CONTENT_TYPE,
                body.content_type
                    .unwrap_or_else(|| "application/octet-stream".to_owned()),
            )
            .body(Cow::Owned(body.bytes)),
        None => builder
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(&[][..])),
    };
    result.unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_and_history_paths_keep_ids_with_slashes_and_hashes() {
        assert_eq!(
            parse("/run%2Frun-3%2Fapi%2Fbooks.http%23login"),
            Some(BodyRef::Run {
                run_id: "run-3".to_owned(),
                request_id: "api/books.http#login".to_owned(),
            })
        );
        assert_eq!(
            parse("/history%2Fe-1%2Fa%20b.http%23%233"),
            Some(BodyRef::History {
                entry_id: "e-1".to_owned(),
                key: "a b.http##3".to_owned(),
            })
        );
    }

    #[test]
    fn malformed_paths_are_refused() {
        for path in [
            "/",
            "/run",
            "/run%2Fx",
            "/other%2Fa%2Fb",
            "/run%2F%2Fb",
            "/run%2Fa%2Fb%ZZ",
        ] {
            assert_eq!(parse(path), None, "{path}");
        }
    }

    #[test]
    fn missing_bodies_are_404_and_found_ones_keep_their_type() {
        assert_eq!(response(None).status(), StatusCode::NOT_FOUND);
        let found = response(Some(Body {
            content_type: Some("application/json".to_owned()),
            bytes: b"{}".to_vec(),
        }));
        assert_eq!(found.status(), StatusCode::OK);
        assert_eq!(found.headers()[header::CONTENT_TYPE], "application/json");
        assert_eq!(found.body().as_ref(), b"{}");
    }
}
