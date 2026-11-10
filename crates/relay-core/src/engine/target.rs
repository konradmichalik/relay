use std::str::FromStr;

use hyper::Uri;
use hyper::http::uri::Authority;

use super::error::{TransportError, TransportErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scheme {
    Http,
    Https,
}

impl Scheme {
    fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }

    fn default_port(self) -> u16 {
        match self {
            Self::Http => 80,
            Self::Https => 443,
        }
    }
}

/// A URL split without decoding or re-encoding anything.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub scheme: Scheme,
    /// Host without IPv6 brackets, as needed for DNS and the TLS server name.
    pub host: String,
    pub port: u16,
    /// `host[:port]` as written, used for the `Host` header.
    pub authority: String,
    /// Origin-form request target (`/path?query`), byte for byte as given.
    pub uri: Uri,
}

impl Target {
    pub fn origin(&self) -> String {
        format!("{}://{}", self.scheme.as_str(), self.authority)
    }

    pub fn same_origin(&self, other: &Target) -> bool {
        self.scheme == other.scheme
            && self.port == other.port
            && self.host.eq_ignore_ascii_case(&other.host)
    }
}

/// The URL is not quoted: it may carry values from private env files or `-P`.
fn invalid(reason: &str) -> TransportError {
    TransportError::new(
        TransportErrorKind::InvalidUrl,
        format!("invalid URL: {reason}"),
    )
}

pub(crate) fn parse(url: &str) -> Result<Target, TransportError> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| invalid("missing scheme"))?;
    let scheme = if scheme.eq_ignore_ascii_case("http") {
        Scheme::Http
    } else if scheme.eq_ignore_ascii_case("https") {
        Scheme::Https
    } else {
        return Err(invalid("unsupported scheme"));
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, target) = rest.split_at(split);
    if authority.is_empty() {
        return Err(invalid("missing host"));
    }
    if authority.contains('@') {
        return Err(invalid("credentials in the URL are not supported"));
    }
    let parsed = Authority::from_str(authority).map_err(|_| invalid("invalid host"))?;
    let port = match explicit_port(authority) {
        None | Some("") => scheme.default_port(),
        Some(port) => port.parse().map_err(|_| invalid("invalid port"))?,
    };
    let target = match target.chars().next() {
        None => "/".to_owned(),
        Some('?') => format!("/{target}"),
        Some(_) => target.to_owned(),
    };
    Ok(Target {
        scheme,
        host: parsed
            .host()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned(),
        port,
        authority: authority.to_owned(),
        uri: origin_form(&target)?,
    })
}

/// `Authority::port` drops a port it cannot parse, which would silently mean the default port.
fn explicit_port(authority: &str) -> Option<&str> {
    let after_host = authority
        .rfind(']')
        .map_or(authority, |end| &authority[end + 1..]);
    after_host.rsplit_once(':').map(|(_, port)| port)
}

/// hyper writes the target from the parsed `Uri`; the round trip check makes sure it would write
/// exactly the given bytes instead of a normalised variant.
fn origin_form(target: &str) -> Result<Uri, TransportError> {
    let uri = Uri::from_str(target)
        .map_err(|_| invalid("request target contains characters HTTP/1.1 cannot carry"))?;
    let written = uri
        .path_and_query()
        .map(hyper::http::uri::PathAndQuery::as_str);
    if written != Some(target) {
        return Err(invalid("request target cannot be sent unchanged"));
    }
    Ok(uri)
}

/// Resolves a `Location` value against the URL that answered with it. Dot segments are kept as
/// written because the target is never normalised.
pub(crate) fn resolve_location(base: &Target, location: &str) -> String {
    if has_scheme(location) {
        return location.to_owned();
    }
    if location.starts_with("//") {
        return format!("{}:{location}", base.scheme.as_str());
    }
    if location.starts_with('/') {
        return format!("{}{location}", base.origin());
    }
    let path = base.uri.path();
    if location.starts_with('?') {
        return format!("{}{path}{location}", base.origin());
    }
    let directory = path.rfind('/').map_or("/", |end| &path[..=end]);
    format!("{}{directory}{location}", base.origin())
}

fn has_scheme(location: &str) -> bool {
    location.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}
