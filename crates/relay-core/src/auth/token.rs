use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use super::config::{Grant, Placement};
use crate::engine::Engine;
use crate::exchange::{RequestOptions, ResolvedRequest, Response};
use crate::resolve::{Masker, finalize_url, form_encode};

/// A successful token response.
pub(super) struct Issued {
    pub access_token: String,
    pub id_token: Option<String>,
    pub expires_in: Option<Duration>,
}

/// Sends the token request of `grant`. Error messages never contain the
/// values `masker` knows (client secret, password, private variables).
pub(super) async fn fetch<E: Engine>(
    engine: &E,
    id: &str,
    grant: &Grant,
    options: &RequestOptions,
    masker: &Masker,
) -> Result<Issued, String> {
    let request = token_request(grant, options)
        .map_err(|message| masker.apply(&format!("`Token URL` of `{id}` is invalid: {message}")))?;
    let response = engine.send(&request).await.map_err(|error| {
        masker.apply(&format!(
            "token request for `{id}` failed ({}): {}",
            error.kind.code(),
            error.message
        ))
    })?;
    issued(id, &response)
}

/// The run's network settings apply to token requests too.
fn token_request(grant: &Grant, options: &RequestOptions) -> Result<ResolvedRequest, String> {
    let mut form = grant.fields.clone();
    form.extend(grant.scope.iter().map(|s| ("scope".to_owned(), s.clone())));
    let mut headers = vec![
        (
            "Content-Type".to_owned(),
            "application/x-www-form-urlencoded".to_owned(),
        ),
        ("Accept".to_owned(), "application/json".to_owned()),
    ];
    match (grant.placement, &grant.client_secret) {
        (Placement::Basic, Some(secret)) => {
            let credentials = STANDARD.encode(format!("{}:{secret}", grant.client_id));
            headers.push(("Authorization".to_owned(), format!("Basic {credentials}")));
        }
        (Placement::InBody, Some(secret)) => {
            form.push(("client_id".to_owned(), grant.client_id.clone()));
            form.push(("client_secret".to_owned(), secret.clone()));
        }
        _ => form.push(("client_id".to_owned(), grant.client_id.clone())),
    }
    form.extend(grant.parameters.iter().cloned());
    headers.extend(grant.headers.iter().cloned());
    let body = form
        .iter()
        .map(|(key, value)| format!("{}={}", form_encode(key), form_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    Ok(ResolvedRequest {
        method: "POST".to_owned(),
        url: finalize_url(&grant.token_url, None, false)?,
        headers,
        body: Some(body.into_bytes()),
        options: options.clone(),
    })
}

fn issued(id: &str, response: &Response) -> Result<Issued, String> {
    let json: Option<Value> = serde_json::from_slice(&response.body).ok();
    if !(200..300).contains(&response.status) {
        let code = json
            .as_ref()
            .and_then(|j| j.get("error"))
            .and_then(Value::as_str)
            .filter(|code| is_error_code(code))
            .map(|code| format!(" ({code})"))
            .unwrap_or_default();
        return Err(format!(
            "token request for `{id}` failed with status {}{code}",
            response.status
        ));
    }
    let text = |key: &str| {
        json.as_ref()
            .and_then(|j| j.get(key))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let access_token = text("access_token").ok_or_else(|| {
        format!(
            "token response for `{id}` (status {}) has no `access_token`",
            response.status
        )
    })?;
    let expires_in = json
        .as_ref()
        .and_then(|j| j.get("expires_in"))
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
        })
        .map(Duration::from_secs);
    Ok(Issued {
        access_token,
        id_token: text("id_token"),
        expires_in,
    })
}

/// RFC 6749 §5.2 error codes are short ASCII words; anything else is not echoed.
fn is_error_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
