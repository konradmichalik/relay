use crate::exchange::Response;

use super::target::{self, Target};

/// Redirects followed before giving up with `transport.too_many_redirects`.
pub const MAX_REDIRECTS: usize = 10;

/// What one request on the wire consists of; changes from hop to hop while following redirects.
#[derive(Debug, Clone)]
pub(crate) struct Hop {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

const BODY_HEADERS: [&str; 3] = ["content-length", "content-type", "transfer-encoding"];
const CREDENTIAL_HEADERS: [&str; 3] = ["authorization", "proxy-authorization", "cookie"];

/// The request to send next, or `None` when `response` is final.
pub(crate) fn next_hop(hop: &Hop, current: &Target, response: &Response) -> Option<Hop> {
    if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    let url = target::resolve_location(current, response.header("location")?);
    let cross_origin = target::parse(&url).map_or(true, |next| !current.same_origin(&next));
    let drops_body = response.status <= 303 && !hop.method.eq_ignore_ascii_case("HEAD");

    let headers = hop
        .headers
        .iter()
        .filter(|(name, _)| {
            let is = |list: &[&str]| list.iter().any(|item| name.eq_ignore_ascii_case(item));
            !(drops_body && is(&BODY_HEADERS)
                || cross_origin && (is(&CREDENTIAL_HEADERS) || name.eq_ignore_ascii_case("host")))
        })
        .cloned()
        .collect();
    Some(Hop {
        method: if drops_body {
            "GET".to_owned()
        } else {
            hop.method.clone()
        },
        url,
        headers,
        body: if drops_body { None } else { hop.body.clone() },
    })
}
