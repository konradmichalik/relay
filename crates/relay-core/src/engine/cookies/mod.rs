//! Cookie jar for one run: stores `Set-Cookie` from responses and sends matching cookies on later
//! requests, redirect hops included.
//!
//! An RFC 6265 subset: `Domain`, `Path`, `Expires`, `Max-Age` and `Secure` are honoured,
//! `HttpOnly` and `SameSite` are ignored (there is no script access to the jar and no cross-site
//! context). Without a public suffix list, a `Domain` attribute without an inner dot is refused
//! unless it names the host itself, and IP hosts only accept host-only cookies. A `Secure` cookie
//! is only stored from and sent to `https`.
//!
//! Order on the wire follows `ijhttp` 2025.2: longer paths first, then by name. Unlike `ijhttp`,
//! which sends cookies set by `localhost` to `127.0.0.1` too, host-only cookies stay with their
//! host.

mod date;

use std::cmp::Reverse;
use std::time::{Duration, SystemTime};

use super::target::{Scheme, Target};
use crate::exchange::Response;

/// Cookies collected during one run. Start a new jar for every run.
#[derive(Debug, Clone, Default)]
pub struct CookieJar {
    cookies: Vec<Cookie>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Cookie {
    name: String,
    value: String,
    /// Lowercase, without a leading dot.
    domain: String,
    host_only: bool,
    path: String,
    secure: bool,
    expires: Option<SystemTime>,
}

impl CookieJar {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty()
    }

    /// Stores every `Set-Cookie` of `response`, which `target` answered.
    pub(crate) fn store(&mut self, target: &Target, response: &Response, now: SystemTime) {
        let values = response
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, value)| value.as_str());
        for value in values {
            if let Some(cookie) = parse(value, target, now) {
                self.insert(cookie, now);
            }
        }
    }

    /// The `Cookie` header value for a request to `target`, `None` when no cookie matches.
    pub(crate) fn header(&self, target: &Target, now: SystemTime) -> Option<String> {
        let path = target.uri.path();
        let mut matching: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|cookie| cookie.matches(target, path, now))
            .collect();
        if matching.is_empty() {
            return None;
        }
        matching.sort_by(|a, b| {
            (Reverse(a.path.len()), &a.name).cmp(&(Reverse(b.path.len()), &b.name))
        });
        let pairs: Vec<String> = matching
            .iter()
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect();
        Some(pairs.join("; "))
    }

    /// Replaces a cookie with the same name, domain and path; an expired one only deletes.
    fn insert(&mut self, cookie: Cookie, now: SystemTime) {
        self.cookies.retain(|stored| {
            !(stored.name == cookie.name
                && stored.domain == cookie.domain
                && stored.path == cookie.path)
        });
        if !cookie.expired(now) {
            self.cookies.push(cookie);
        }
    }
}

impl Cookie {
    fn expired(&self, now: SystemTime) -> bool {
        self.expires.is_some_and(|expires| expires <= now)
    }

    fn matches(&self, target: &Target, path: &str, now: SystemTime) -> bool {
        let host = target.host.to_ascii_lowercase();
        let domain_ok = if self.host_only {
            host == self.domain
        } else {
            domain_match(&host, &self.domain)
        };
        domain_ok
            && path_match(path, &self.path)
            && (!self.secure || target.scheme == Scheme::Https)
            && !self.expired(now)
    }
}

/// One `Set-Cookie` value (RFC 6265 §5.2 and §5.3); `None` when the cookie must be ignored.
fn parse(text: &str, target: &Target, now: SystemTime) -> Option<Cookie> {
    let mut sections = text.split(';');
    let (name, value) = sections.next()?.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut attributes = Attributes::default();
    for attribute in sections {
        attributes.apply(attribute, now);
    }
    let host = target.host.to_ascii_lowercase();
    let (domain, host_only) = match attributes.domain {
        Some(domain) if domain != host => {
            let allowed = domain.contains('.') && !is_ip(&host) && domain_match(&host, &domain);
            if !allowed {
                return None;
            }
            (domain, false)
        }
        Some(domain) => (domain, false),
        None => (host, true),
    };
    if attributes.secure && target.scheme != Scheme::Https {
        return None;
    }
    Some(Cookie {
        name: name.to_owned(),
        value: value.trim().to_owned(),
        domain,
        host_only,
        path: attributes
            .path
            .unwrap_or_else(|| default_path(target.uri.path())),
        secure: attributes.secure,
        expires: attributes.max_age.or(attributes.expires),
    })
}

#[derive(Default)]
struct Attributes {
    domain: Option<String>,
    path: Option<String>,
    secure: bool,
    expires: Option<SystemTime>,
    max_age: Option<SystemTime>,
}

impl Attributes {
    fn apply(&mut self, attribute: &str, now: SystemTime) {
        let (key, value) = attribute.split_once('=').unwrap_or((attribute, ""));
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "expires" => {
                if let Some(expires) = date::parse(value) {
                    self.expires = Some(expires);
                }
            }
            "max-age" => {
                if let Some(max_age) = max_age(value, now) {
                    self.max_age = Some(max_age);
                }
            }
            "domain" => {
                let domain = value.trim_start_matches('.').to_ascii_lowercase();
                if !domain.is_empty() {
                    self.domain = Some(domain);
                }
            }
            "path" => {
                self.path = value.starts_with('/').then(|| value.to_owned());
            }
            "secure" => self.secure = true,
            _ => {}
        }
    }
}

/// Zero or negative means "expire now"; the earliest representable time stands in for that.
fn max_age(value: &str, now: SystemTime) -> Option<SystemTime> {
    let seconds: i64 = value.parse().ok()?;
    let expires = match u64::try_from(seconds) {
        Ok(0) | Err(_) => SystemTime::UNIX_EPOCH,
        Ok(seconds) => now
            .checked_add(Duration::from_secs(seconds))
            .unwrap_or(now + Duration::from_secs(u64::from(u32::MAX))),
    };
    Some(expires)
}

fn domain_match(host: &str, domain: &str) -> bool {
    host == domain
        || (!is_ip(host)
            && host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.')))
}

fn is_ip(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
}

fn path_match(request: &str, cookie: &str) -> bool {
    request == cookie
        || request
            .strip_prefix(cookie)
            .is_some_and(|rest| cookie.ends_with('/') || rest.starts_with('/'))
}

fn default_path(request: &str) -> String {
    match request.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(end) => request[..end].to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::target;
    use crate::exchange::Timings;

    fn at(url: &str) -> Target {
        target::parse(url).expect("valid URL")
    }

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }

    fn response(set_cookies: &[&str]) -> Response {
        Response {
            status: 200,
            headers: set_cookies
                .iter()
                .map(|value| ("set-cookie".to_owned(), (*value).to_owned()))
                .collect(),
            body: Vec::new(),
            timings: Timings::default(),
            redirects: Vec::new(),
        }
    }

    fn jar_from(url: &str, set_cookies: &[&str]) -> CookieJar {
        let mut jar = CookieJar::new();
        jar.store(&at(url), &response(set_cookies), now());
        jar
    }

    fn header(jar: &CookieJar, url: &str) -> Option<String> {
        jar.header(&at(url), now())
    }

    #[test]
    fn host_only_cookie_goes_back_to_its_host_only() {
        let jar = jar_from("http://api.test/login", &["sess=abc; Path=/"]);
        assert_eq!(
            header(&jar, "http://api.test/x").as_deref(),
            Some("sess=abc")
        );
        assert_eq!(header(&jar, "http://sub.api.test/x"), None);
        assert_eq!(header(&jar, "http://other.test/x"), None);
    }

    #[test]
    fn domain_cookie_reaches_subdomains() {
        let jar = jar_from("http://www.shop.test/", &["d=1; Domain=.shop.test"]);
        assert_eq!(
            header(&jar, "http://api.shop.test/").as_deref(),
            Some("d=1")
        );
        assert_eq!(header(&jar, "http://shop.test/").as_deref(), Some("d=1"));
        assert_eq!(header(&jar, "http://evilshop.test/"), None);
    }

    #[test]
    fn foreign_or_top_level_domains_are_refused() {
        assert!(jar_from("http://www.shop.test/", &["a=1; Domain=other.test"]).is_empty());
        assert!(jar_from("http://www.shop.test/", &["a=1; Domain=test"]).is_empty());
        assert!(jar_from("http://127.0.0.1/", &["a=1; Domain=0.0.1"]).is_empty());
        assert!(!jar_from("http://localhost/", &["a=1; Domain=localhost"]).is_empty());
    }

    #[test]
    fn path_scopes_cookies_and_orders_them() {
        let jar = jar_from(
            "http://h.test/",
            &["sess=1; Path=/", "other=2; Path=/other", "b=3; Path=/"],
        );
        assert_eq!(
            header(&jar, "http://h.test/echo").as_deref(),
            Some("b=3; sess=1")
        );
        assert_eq!(
            header(&jar, "http://h.test/other/x?q=1").as_deref(),
            Some("other=2; b=3; sess=1")
        );
        assert_eq!(
            header(&jar, "http://h.test/otherwise").as_deref(),
            Some("b=3; sess=1")
        );
    }

    #[test]
    fn default_path_is_the_request_directory() {
        let jar = jar_from("http://h.test/api/login?x=1", &["a=1"]);
        assert_eq!(header(&jar, "http://h.test/api/me").as_deref(), Some("a=1"));
        assert_eq!(header(&jar, "http://h.test/apix"), None);
        assert_eq!(header(&jar, "http://h.test/"), None);
    }

    #[test]
    fn same_name_replaces_and_expiry_deletes() {
        let mut jar = jar_from("http://h.test/", &["a=1; Path=/"]);
        jar.store(&at("http://h.test/"), &response(&["a=2; Path=/"]), now());
        assert_eq!(header(&jar, "http://h.test/").as_deref(), Some("a=2"));
        jar.store(
            &at("http://h.test/"),
            &response(&["a=; Max-Age=0; Path=/"]),
            now(),
        );
        assert!(jar.is_empty());
    }

    #[test]
    fn expires_and_max_age() {
        let jar = jar_from(
            "http://h.test/",
            &[
                "past=1; Expires=Thu, 01 Jan 2015 00:00:00 GMT",
                "future=1; Expires=Fri, 01 Jan 2100 00:00:00 GMT",
                "short=1; Max-Age=10",
                "both=1; Max-Age=10; Expires=Thu, 01 Jan 2015 00:00:00 GMT",
            ],
        );
        assert_eq!(
            header(&jar, "http://h.test/").as_deref(),
            Some("both=1; future=1; short=1")
        );
        let later = now() + Duration::from_secs(11);
        assert_eq!(
            jar.header(&at("http://h.test/"), later).as_deref(),
            Some("future=1")
        );
    }

    #[test]
    fn secure_cookies_need_https() {
        assert!(jar_from("http://h.test/", &["s=1; Secure"]).is_empty());
        let jar = jar_from("https://h.test/", &["s=1; Secure; HttpOnly"]);
        assert_eq!(header(&jar, "https://h.test/").as_deref(), Some("s=1"));
        assert_eq!(header(&jar, "http://h.test/"), None);
    }

    #[test]
    fn malformed_cookies_are_ignored() {
        assert!(jar_from("http://h.test/", &["novalue", "=1", ""]).is_empty());
    }

    #[test]
    fn values_keep_inner_equals_signs() {
        let jar = jar_from("http://h.test/", &["token=a=b==; Path=/"]);
        assert_eq!(
            header(&jar, "http://h.test/").as_deref(),
            Some("token=a=b==")
        );
    }
}
