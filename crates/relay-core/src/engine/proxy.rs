//! Proxy selection from `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY` (each also in
//! lowercase, which wins). Only `http://` proxies are supported: plain-http targets are sent to
//! the proxy in absolute form, https targets through a `CONNECT` tunnel. `user:pass@` in the
//! proxy URL becomes `Proxy-Authorization: Basic`. A manual proxy ([`ProxyConfig::manual`],
//! `--proxy`) serves both schemes. macOS system proxy settings are not read.

use std::fmt::Write as _;
use std::str::FromStr;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hyper::http::uri::Authority;

use super::error::{TransportError, TransportErrorKind};
use super::target::{Scheme, Target};

/// Which proxy, if any, each request goes through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProxyConfig {
    http: Option<Proxy>,
    https: Option<Proxy>,
    /// Lowercased host suffixes without a leading dot; `*` bypasses every proxy.
    no_proxy: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Proxy {
    pub host: String,
    pub port: u16,
    /// `Proxy-Authorization` value from the credentials in the proxy URL.
    pub authorization: Option<String>,
}

impl ProxyConfig {
    /// No proxy for any request.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// Reads the proxy variables from the process environment.
    ///
    /// # Errors
    ///
    /// `transport.proxy` when a proxy URL cannot be used.
    pub fn from_env() -> Result<Self, TransportError> {
        Self::from_vars(|name| std::env::var(name).ok())
    }

    /// Like [`Self::from_env`], with the variables taken from `var`.
    ///
    /// # Errors
    ///
    /// `transport.proxy` when a proxy URL cannot be used.
    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Result<Self, TransportError> {
        let first = |names: &[&str]| {
            names
                .iter()
                .filter_map(|name| var(name))
                .find(|value| !value.trim().is_empty())
        };
        let all = ["all_proxy", "ALL_PROXY"];
        let pick = |names: [&str; 2]| {
            first(&names)
                .or_else(|| first(&all))
                .map(|url| parse_proxy(&url, "invalid proxy URL in the environment"))
                .transpose()
        };
        let no_proxy = first(&["no_proxy", "NO_PROXY"])
            .map(|list| bypass_list(&list))
            .unwrap_or_default();
        Ok(Self {
            http: pick(["http_proxy", "HTTP_PROXY"])?,
            https: pick(["https_proxy", "HTTPS_PROXY"])?,
            no_proxy,
        })
    }

    /// One proxy for http and https targets, bypassed for the hosts in the comma-separated
    /// `no_proxy` list (same rules as `NO_PROXY`).
    ///
    /// # Errors
    ///
    /// `transport.proxy` when `url` cannot be used; the message does not quote it.
    pub fn manual(url: &str, no_proxy: &str) -> Result<Self, TransportError> {
        let proxy = parse_proxy(url, "invalid proxy URL")?;
        Ok(Self {
            http: Some(proxy.clone()),
            https: Some(proxy),
            no_proxy: bypass_list(no_proxy),
        })
    }

    /// The same proxies with the comma-separated `no_proxy` list instead of the current one.
    #[must_use]
    pub fn with_no_proxy(self, no_proxy: &str) -> Self {
        Self {
            no_proxy: bypass_list(no_proxy),
            ..self
        }
    }

    pub(crate) fn for_target(&self, target: &Target) -> Option<&Proxy> {
        let proxy = match target.scheme {
            Scheme::Http => self.http.as_ref(),
            Scheme::Https => self.https.as_ref(),
        }?;
        (!self.bypasses(&target.host)).then_some(proxy)
    }

    fn bypasses(&self, host: &str) -> bool {
        let host = normalise_host(host);
        self.no_proxy.iter().any(|entry| {
            entry == "*"
                || host == *entry
                || host
                    .strip_suffix(entry.as_str())
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
    }
}

fn bypass_list(list: &str) -> Vec<String> {
    list.split(',')
        .map(|entry| normalise_host(entry.trim()))
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// Lowercase, without IPv6 brackets, a leading `*.` or `.`, or a trailing dot.
fn normalise_host(host: &str) -> String {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = host
        .strip_prefix("*.")
        .or_else(|| host.strip_prefix('.'))
        .unwrap_or(host);
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// The proxy URL is never quoted in errors: it may carry credentials.
fn parse_proxy(url: &str, context: &str) -> Result<Proxy, TransportError> {
    let invalid = |reason: &str| {
        TransportError::new(TransportErrorKind::Proxy, format!("{context}: {reason}"))
    };
    let url = url.trim();
    let rest = match url.split_once("://") {
        None => url,
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
        Some(_) => return Err(invalid("only http:// proxies are supported")),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (Some(userinfo), host_port),
        None => (None, authority),
    };
    let parsed = Authority::from_str(host_port).map_err(|_| invalid("invalid host"))?;
    if parsed.host().is_empty() {
        return Err(invalid("missing host"));
    }
    let authorization = userinfo.map(|userinfo| {
        let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
        let credentials = format!("{}:{}", percent_decode(user), percent_decode(password));
        format!("Basic {}", STANDARD.encode(credentials))
    });
    Ok(Proxy {
        host: parsed
            .host()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned(),
        port: parsed.port_u16().unwrap_or(80),
        authorization,
    })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The `CONNECT` request head that opens a tunnel to `target`.
pub(crate) fn connect_head(target: &Target, proxy: &Proxy) -> String {
    let authority = if target.host.contains(':') {
        format!("[{}]:{}", target.host, target.port)
    } else {
        format!("{}:{}", target.host, target.port)
    };
    let mut head = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
    if let Some(authorization) = &proxy.authorization {
        let _ = write!(head, "Proxy-Authorization: {authorization}\r\n");
    }
    head.push_str("\r\n");
    head
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::target;

    fn config(vars: &[(&str, &str)]) -> ProxyConfig {
        ProxyConfig::from_vars(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
        .expect("config")
    }

    fn proxied(config: &ProxyConfig, url: &str) -> Option<(String, u16)> {
        let target = target::parse(url).expect("url");
        config
            .for_target(&target)
            .map(|proxy| (proxy.host.clone(), proxy.port))
    }

    #[test]
    fn proxies_are_picked_by_scheme_with_all_proxy_as_fallback() {
        let config = config(&[
            ("HTTP_PROXY", "http://h:3128"),
            ("ALL_PROXY", "http://all:8080/"),
        ]);
        assert_eq!(proxied(&config, "http://x/"), Some(("h".into(), 3128)));
        assert_eq!(proxied(&config, "https://x/"), Some(("all".into(), 8080)));
    }

    #[test]
    fn lowercase_wins_and_empty_values_are_ignored() {
        let config = config(&[
            ("http_proxy", "lower:1"),
            ("HTTP_PROXY", "upper:2"),
            ("https_proxy", " "),
            ("HTTPS_PROXY", "s:3"),
        ]);
        assert_eq!(proxied(&config, "http://x/"), Some(("lower".into(), 1)));
        assert_eq!(proxied(&config, "https://x/"), Some(("s".into(), 3)));
    }

    #[test]
    fn no_proxy_matches_hosts_suffixes_ips_and_star() {
        let config = config(&[
            ("HTTP_PROXY", "p:1"),
            (
                "NO_PROXY",
                "localhost, .internal.test,example.org,10.0.0.1,[::1]",
            ),
        ]);
        for url in [
            "http://localhost:8080/",
            "http://a.internal.test/",
            "http://internal.test/",
            "http://EXAMPLE.org/",
            "http://api.example.org/",
            "http://10.0.0.1/",
            "http://[::1]:80/",
        ] {
            assert_eq!(proxied(&config, url), None, "{url}");
        }
        for url in [
            "http://badexample.org/",
            "http://10.0.0.11/",
            "http://other/",
        ] {
            assert!(proxied(&config, url).is_some(), "{url}");
        }
        let star = self::config(&[("HTTP_PROXY", "p:1"), ("no_proxy", "*")]);
        assert_eq!(proxied(&star, "http://anything/"), None);
    }

    #[test]
    fn credentials_become_basic_proxy_authorization() {
        let config = config(&[("HTTP_PROXY", "http://us%40er:p%3Ass@h:1")]);
        let target = target::parse("http://x/").expect("url");
        let proxy = config.for_target(&target).expect("proxy");
        assert_eq!(
            proxy.authorization.as_deref(),
            Some(format!("Basic {}", STANDARD.encode("us@er:p:ss")).as_str())
        );
    }

    #[test]
    fn unsupported_proxy_urls_fail_without_quoting_the_url() {
        for url in [
            "socks5://u:secret@h:1",
            "https://u:secret@h:1",
            "http://u:secret@",
        ] {
            let error = ProxyConfig::from_vars(|name| (name == "HTTP_PROXY").then(|| url.into()))
                .expect_err(url);
            assert_eq!(error.kind, TransportErrorKind::Proxy);
            assert!(!error.message.contains("secret"), "{}", error.message);
        }
    }

    #[test]
    fn a_manual_proxy_serves_both_schemes_and_honours_its_bypass_list() {
        let config =
            ProxyConfig::manual("http://p:3128", " localhost, .internal.test ").expect("manual");
        assert_eq!(proxied(&config, "http://x/"), Some(("p".into(), 3128)));
        assert_eq!(proxied(&config, "https://x/"), Some(("p".into(), 3128)));
        assert_eq!(proxied(&config, "http://localhost/"), None);
        assert_eq!(proxied(&config, "https://a.internal.test/"), None);
    }

    #[test]
    fn an_invalid_manual_proxy_names_the_reason_but_not_the_url() {
        let error = ProxyConfig::manual("socks5://u:secret@h:1", "").expect_err("socks");
        assert_eq!(error.kind, TransportErrorKind::Proxy);
        assert_eq!(
            error.message,
            "invalid proxy URL: only http:// proxies are supported"
        );
    }

    #[test]
    fn a_bypass_list_replaces_the_one_from_the_environment() {
        let config =
            config(&[("HTTP_PROXY", "p:1"), ("NO_PROXY", "a.test")]).with_no_proxy("b.test");
        assert!(proxied(&config, "http://a.test/").is_some());
        assert_eq!(proxied(&config, "http://b.test/"), None);
    }

    #[test]
    fn connect_head_names_the_target_and_carries_credentials() {
        let config = config(&[("HTTPS_PROXY", "http://u:p@h:1")]);
        let target = target::parse("https://[::1]:8443/x").expect("url");
        let proxy = config.for_target(&target).expect("proxy");
        assert_eq!(
            connect_head(&target, proxy),
            "CONNECT [::1]:8443 HTTP/1.1\r\nHost: [::1]:8443\r\nProxy-Authorization: Basic dTpw\r\n\r\n"
        );
    }
}
