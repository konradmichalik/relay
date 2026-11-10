use hyper::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use hyper::{Response, StatusCode};
use serde_json::{Map, Value};
use std::time::Duration;

use crate::response::{Body, JSON, TEXT, with_body};

/// Response settings taken from the `__` query parameters.
pub struct Control {
    pub status: StatusCode,
    pub delay: Duration,
    pub headers: HeaderMap,
    pub body: Option<String>,
}

/// Splits the query into the echoed parameters and the control parameters.
pub fn split_query(query: Option<&str>) -> Result<(Map<String, Value>, Control), String> {
    let mut echoed = Map::new();
    let mut control = Control {
        status: StatusCode::OK,
        delay: Duration::ZERO,
        headers: HeaderMap::new(),
        body: None,
    };
    for (key, value) in form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
        if key.starts_with("__") {
            control.apply(&key, value.into_owned())?;
            continue;
        }
        let entry = echoed
            .entry(key.into_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(values) = entry {
            values.push(Value::String(value.into_owned()));
        }
    }
    Ok((echoed, control))
}

impl Control {
    fn apply(&mut self, key: &str, value: String) -> Result<(), String> {
        match key {
            "__status" => self.status = parse_status(&value)?,
            "__delay" => self.delay = parse_delay(&value)?,
            "__header" => {
                let (name, value) = parse_header(&value)?;
                self.headers.append(name, value);
            }
            "__body" => self.body = Some(value),
            _ => {}
        }
        Ok(())
    }

    /// Answers with the `__body` text if given, otherwise with the echo object.
    pub fn respond(self, echo: &Value) -> Response<Body> {
        let (content_type, body) = match self.body {
            Some(body) if serde_json::from_str::<Value>(&body).is_ok() => (JSON, body),
            Some(body) => (TEXT, body),
            None => (JSON, echo.to_string()),
        };
        let has_own_content_type = self.headers.contains_key(CONTENT_TYPE);
        let mut response = with_body(
            self.status,
            (!has_own_content_type).then_some(content_type),
            body,
        );
        for (name, value) in &self.headers {
            response.headers_mut().append(name, value.clone());
        }
        response
    }
}

fn parse_status(value: &str) -> Result<StatusCode, String> {
    value
        .parse::<u16>()
        .ok()
        .and_then(|code| StatusCode::from_u16(code).ok())
        .ok_or_else(|| format!("invalid __status: {value}"))
}

fn parse_delay(value: &str) -> Result<Duration, String> {
    value
        .parse::<u64>()
        .map(Duration::from_millis)
        .map_err(|_| format!("invalid __delay: {value}"))
}

fn parse_header(value: &str) -> Result<(HeaderName, HeaderValue), String> {
    let invalid = || format!("invalid __header, expected Name:Value: {value}");
    let (name, header_value) = value.split_once(':').ok_or_else(invalid)?;
    let name = HeaderName::from_bytes(name.trim().as_bytes()).map_err(|_| invalid())?;
    let header_value = HeaderValue::from_str(header_value.trim()).map_err(|_| invalid())?;
    Ok((name, header_value))
}
