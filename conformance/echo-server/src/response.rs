use http_body_util::Full;
use hyper::body::Bytes;
use hyper::header::{CONTENT_TYPE, HeaderValue};
use hyper::{Response, StatusCode};
use serde_json::Value;

pub type Body = Full<Bytes>;

pub const JSON: HeaderValue = HeaderValue::from_static("application/json");
pub const TEXT: HeaderValue = HeaderValue::from_static("text/plain");

pub fn with_body(
    status: StatusCode,
    content_type: Option<HeaderValue>,
    body: impl Into<Bytes>,
) -> Response<Body> {
    let mut response = Response::new(Full::new(body.into()));
    *response.status_mut() = status;
    if let Some(content_type) = content_type {
        response.headers_mut().insert(CONTENT_TYPE, content_type);
    }
    response
}

pub fn json(status: StatusCode, value: &Value) -> Response<Body> {
    with_body(status, Some(JSON), value.to_string())
}

pub fn text(status: StatusCode, message: &str) -> Response<Body> {
    with_body(status, Some(TEXT), message.to_owned())
}

pub fn empty(status: StatusCode) -> Response<Body> {
    with_body(status, None, Bytes::new())
}
