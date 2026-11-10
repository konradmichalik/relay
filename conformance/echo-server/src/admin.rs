use hyper::{Method, Response, StatusCode};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

use crate::State;
use crate::response::{Body, empty, json, text};

/// Answers the `/__` endpoints. None of them is recorded.
pub fn handle(method: &Method, path: &str, body: &[u8], state: &State) -> Response<Body> {
    if path == "/__health" {
        return match *method {
            Method::GET => text(StatusCode::OK, "ok"),
            _ => method_not_allowed(),
        };
    }
    if let Some(id) = run_id(path, "/__runs/") {
        return runs(method, &id, state);
    }
    if let Some(id) = run_id(path, "/__globals/") {
        return globals(method, &id, body, state);
    }
    text(StatusCode::NOT_FOUND, "unknown endpoint")
}

/// Run ids arrive raw in the header but percent-encoded in the path, so the path segment is decoded.
fn run_id(path: &str, prefix: &str) -> Option<String> {
    let id = path.strip_prefix(prefix).filter(|id| !id.is_empty())?;
    Some(percent_decode_str(id).decode_utf8_lossy().into_owned())
}

fn runs(method: &Method, id: &str, state: &State) -> Response<Body> {
    match *method {
        Method::GET => {
            let recorded = state.lock().runs.get(id).cloned().unwrap_or_default();
            json(StatusCode::OK, &Value::Array(recorded))
        }
        Method::DELETE => {
            state.lock().runs.remove(id);
            empty(StatusCode::NO_CONTENT)
        }
        _ => method_not_allowed(),
    }
}

fn globals(method: &Method, id: &str, body: &[u8], state: &State) -> Response<Body> {
    match *method {
        Method::GET => {
            let stored = state
                .lock()
                .globals
                .get(id)
                .cloned()
                .unwrap_or_else(|| json!({}));
            json(StatusCode::OK, &stored)
        }
        Method::POST => match serde_json::from_slice::<Value>(body) {
            Ok(value) => {
                state.lock().globals.insert(id.to_owned(), value);
                empty(StatusCode::NO_CONTENT)
            }
            Err(error) => text(
                StatusCode::BAD_REQUEST,
                &format!("body is not JSON: {error}"),
            ),
        },
        _ => method_not_allowed(),
    }
}

fn method_not_allowed() -> Response<Body> {
    text(StatusCode::METHOD_NOT_ALLOWED, "method not allowed")
}
