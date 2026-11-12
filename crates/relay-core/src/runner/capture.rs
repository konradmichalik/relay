use super::events::ReceivedResponse;
use crate::exchange::{Redirect, ResolvedRequest, Response};
use crate::report::{Exchange, LoggedBody};
use crate::resolve::Masker;

/// Bodies longer than this many bytes are cut in the log.
pub const LOG_BODY_LIMIT: usize = 64 * 1024;

/// How much of each exchange a run keeps in its results.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Capture {
    /// Method, URL and status only, as in every result.
    #[default]
    None,
    Headers,
    /// Headers and bodies.
    Bodies,
}

/// The exchange for the log, masked before bodies are cut so no part of a secret survives the cut.
pub(super) fn capture(
    level: Capture,
    sent: &ResolvedRequest,
    response: Option<&Response>,
    masker: &Masker,
) -> Option<Exchange> {
    if level == Capture::None {
        return None;
    }
    let headers = |headers: &[(String, String)]| masked_headers(headers, masker);
    let body = |bytes: &[u8]| (level == Capture::Bodies).then(|| logged_body(bytes, masker));
    Some(Exchange {
        request_headers: headers(&sent.headers),
        request_body: sent.body.as_deref().and_then(body),
        response_headers: response.map(|r| headers(&r.headers)).unwrap_or_default(),
        response_body: response
            .filter(|r| !r.body.is_empty())
            .and_then(|r| body(&r.body)),
    })
}

/// The received response with private values masked, for the `responseReceived` event.
pub(super) fn received(response: &Response, masker: &Masker) -> ReceivedResponse {
    ReceivedResponse {
        status: response.status,
        duration: response.timings.total,
        size_bytes: response.body.len(),
        timings: response.timings.clone(),
        headers: masked_headers(&response.headers, masker),
        redirects: response
            .redirects
            .iter()
            .map(|redirect| Redirect {
                status: redirect.status,
                url: masker.apply(&redirect.url),
                location: masker.apply(&redirect.location),
            })
            .collect(),
        // Binary bodies stay as received: masking works on text, and a cut-up secret in binary
        // data is no more readable than the bytes around it.
        body: std::str::from_utf8(&response.body).map_or_else(
            |_| response.body.clone(),
            |text| masker.apply(text).into_bytes(),
        ),
    }
}

fn masked_headers(headers: &[(String, String)], masker: &Masker) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| (name.clone(), masker.apply(value)))
        .collect()
}

fn logged_body(bytes: &[u8], masker: &Masker) -> LoggedBody {
    let text = std::str::from_utf8(bytes)
        .ok()
        .map(|text| masker.apply(text));
    LoggedBody {
        truncated: text
            .as_ref()
            .is_some_and(|text| text.len() > LOG_BODY_LIMIT),
        text: text.map(|text| cut(&text, LOG_BODY_LIMIT)),
        size_bytes: bytes.len(),
    }
}

/// The longest prefix of at most `limit` bytes that ends on a character boundary.
fn cut(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let end = (0..=limit)
        .rev()
        .find(|&idx| text.is_char_boundary(idx))
        .unwrap_or(0);
    text[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_on_character_boundaries() {
        assert_eq!(cut("aé", 2), "a");
        assert_eq!(cut("abc", 3), "abc");
    }
}
