//! Network flags shared by `relay run` and `relay send`. Timeouts take milliseconds and keep
//! the `ijhttp` names (`--connect-timeout`, `-t`/`--socket-timeout`, `--proxy`), so CI scripts
//! can switch; the defaults stay those of the `IntelliJ` HTTP Client (60 s).

use std::sync::Arc;
use std::time::Duration;

use clap::Args;
use relay_core::RequestOptions;
use relay_core::engine::{MAX_REDIRECTS, ProxyConfig};

#[derive(Args)]
pub struct NetworkArgs {
    /// Connect timeout in milliseconds (DNS, TCP and TLS), default 60000.
    #[arg(long, value_name = "MS", value_parser = parse_millis)]
    connect_timeout: Option<Duration>,
    /// Read timeout in milliseconds (first byte and download), default 60000.
    #[arg(short = 't', long, value_name = "MS", value_parser = parse_millis)]
    socket_timeout: Option<Duration>,
    /// Redirects followed per request before `transport.too_many_redirects`.
    #[arg(long, value_name = "N", default_value_t = MAX_REDIRECTS)]
    max_redirects: usize,
    /// HTTP proxy for every request, `http://[user:password@]host:port`; replaces `*_PROXY`.
    #[arg(long, value_name = "URL")]
    proxy: Option<String>,
    /// Hosts reached without a proxy, comma-separated as in `NO_PROXY`; `*` turns proxies off.
    #[arg(long, value_name = "HOSTS")]
    no_proxy: Option<String>,
}

/// Why the flags cannot be used: `usage.invalid_proxy` (exit 64) for `--proxy`, or
/// `transport.proxy` (exit 2) when `--no-proxy` meets broken proxy variables, as in the engine.
pub struct NetworkError {
    pub kind: &'static str,
    pub message: String,
}

impl NetworkArgs {
    /// The options every request starts from; directives of a request still win.
    pub fn request_defaults(&self) -> Result<RequestOptions, NetworkError> {
        let defaults = RequestOptions::default();
        Ok(RequestOptions {
            connection_timeout: self.connect_timeout.unwrap_or(defaults.connection_timeout),
            read_timeout: self.socket_timeout.unwrap_or(defaults.read_timeout),
            max_redirects: self.max_redirects,
            proxy: self.proxy()?.map(Arc::new),
            ..defaults
        })
    }

    fn proxy(&self) -> Result<Option<ProxyConfig>, NetworkError> {
        let no_proxy = self.no_proxy.as_deref();
        match (&self.proxy, no_proxy) {
            (Some(url), list) => ProxyConfig::manual(url, list.unwrap_or_default())
                .map(Some)
                .map_err(|error| NetworkError {
                    kind: "usage.invalid_proxy",
                    message: format!("--proxy: {}", error.message),
                }),
            (None, Some(list)) => ProxyConfig::from_env()
                .map(|config| Some(config.with_no_proxy(list)))
                .map_err(|error| NetworkError {
                    kind: "transport.proxy",
                    message: error.message,
                }),
            (None, None) => Ok(None),
        }
    }
}

fn parse_millis(raw: &str) -> Result<Duration, String> {
    match raw.parse::<u64>() {
        Ok(0) => Err("must be at least 1 millisecond".to_owned()),
        Ok(millis) => Ok(Duration::from_millis(millis)),
        Err(_) => Err("expected a whole number of milliseconds".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milliseconds_must_be_positive_whole_numbers() {
        assert_eq!(parse_millis("250"), Ok(Duration::from_millis(250)));
        assert!(parse_millis("0").is_err());
        assert!(parse_millis("1.5").is_err());
        assert!(parse_millis("5s").is_err());
    }
}
