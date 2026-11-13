//! Settings › Network (concept §6.9): timeouts, redirect limit and proxy for every run and send
//! of the app, stored app-wide in `app.json`. Only what the engine honours is offered; the
//! `relay run` equivalent repeats the values that differ from the defaults.

use std::sync::Arc;
use std::time::Duration;

use relay_core::RequestOptions;
use relay_core::engine::{MAX_REDIRECTS, ProxyConfig};
use serde::{Deserialize, Serialize};

/// Values above this are refused; a day is far beyond any request the app should wait for.
const MAX_TIMEOUT_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_REDIRECT_LIMIT: u32 = 100;

/// Where requests go: the `*_PROXY` variables the app was started with, straight to the
/// server, or one proxy given here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    #[default]
    Environment,
    None,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NetworkSettings {
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub max_redirects: u32,
    pub proxy: ProxyMode,
    /// `http://host:port`; kept while another mode is chosen. Never holds credentials.
    pub proxy_url: String,
    /// Hosts reached without the manual proxy, comma-separated as in `NO_PROXY`.
    pub no_proxy: String,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        let defaults = RequestOptions::default();
        Self {
            connect_timeout_ms: millis(defaults.connection_timeout),
            read_timeout_ms: millis(defaults.read_timeout),
            max_redirects: u32::try_from(MAX_REDIRECTS).unwrap_or(u32::MAX),
            proxy: ProxyMode::Environment,
            proxy_url: String::new(),
            no_proxy: String::new(),
        }
    }
}

/// A setting that cannot be stored or used; `kind` names the field (`usage.invalid_proxy`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkError {
    pub kind: &'static str,
    pub message: String,
}

impl NetworkSettings {
    /// Refuses values the engine cannot use and proxy URLs with credentials, which would end up
    /// in `app.json` in plain text.
    pub fn validate(&self) -> Result<(), NetworkError> {
        let error = |kind, message: &str| {
            Err(NetworkError {
                kind,
                message: message.to_owned(),
            })
        };
        for (kind, value) in [
            ("usage.invalid_connect_timeout", self.connect_timeout_ms),
            ("usage.invalid_read_timeout", self.read_timeout_ms),
        ] {
            if !(1..=MAX_TIMEOUT_MS).contains(&value) {
                return error(kind, "must be between 1 ms and 24 hours");
            }
        }
        if self.max_redirects > MAX_REDIRECT_LIMIT {
            return error("usage.invalid_max_redirects", "must be between 0 and 100");
        }
        // The URL is stored in every mode, so its credentials would be too.
        if has_credentials(&self.proxy_url) {
            return error(
                "usage.invalid_proxy",
                "credentials are not stored; set HTTPS_PROXY with them and choose Environment",
            );
        }
        if self.proxy == ProxyMode::Manual {
            self.proxy_config().map_err(|message| NetworkError {
                kind: "usage.invalid_proxy",
                message,
            })?;
        }
        Ok(())
    }

    /// The options every request of a run starts from; directives of a request still win.
    pub fn request_defaults(&self) -> Result<RequestOptions, String> {
        let proxy = match self.proxy {
            ProxyMode::Environment => None,
            ProxyMode::None => Some(ProxyConfig::none()),
            ProxyMode::Manual => Some(self.proxy_config()?),
        };
        Ok(RequestOptions {
            connection_timeout: Duration::from_millis(self.connect_timeout_ms),
            read_timeout: Duration::from_millis(self.read_timeout_ms),
            max_redirects: usize::try_from(self.max_redirects).unwrap_or(usize::MAX),
            proxy: proxy.map(Arc::new),
            ..RequestOptions::default()
        })
    }

    /// The `relay run` flags that give a run these settings; none for the defaults.
    pub fn cli_flags(&self) -> Vec<String> {
        let defaults = Self::default();
        let mut flags = Vec::new();
        let mut flag = |name: &str, value: String| flags.extend([name.to_owned(), value]);
        if self.connect_timeout_ms != defaults.connect_timeout_ms {
            flag("--connect-timeout", self.connect_timeout_ms.to_string());
        }
        if self.read_timeout_ms != defaults.read_timeout_ms {
            flag("--socket-timeout", self.read_timeout_ms.to_string());
        }
        if self.max_redirects != defaults.max_redirects {
            flag("--max-redirects", self.max_redirects.to_string());
        }
        match self.proxy {
            ProxyMode::Environment => {}
            ProxyMode::None => flag("--no-proxy", "*".to_owned()),
            ProxyMode::Manual => {
                flag("--proxy", self.proxy_url.trim().to_owned());
                if !self.no_proxy.trim().is_empty() {
                    flag("--no-proxy", self.no_proxy.trim().to_owned());
                }
            }
        }
        flags
    }

    fn proxy_config(&self) -> Result<ProxyConfig, String> {
        ProxyConfig::manual(self.proxy_url.trim(), &self.no_proxy).map_err(|error| error.message)
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// `user[:password]@` before the host.
fn has_credentials(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#'])
        .next()
        .is_some_and(|authority| authority.contains('@'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual(url: &str, no_proxy: &str) -> NetworkSettings {
        NetworkSettings {
            proxy: ProxyMode::Manual,
            proxy_url: url.to_owned(),
            no_proxy: no_proxy.to_owned(),
            ..NetworkSettings::default()
        }
    }

    #[test]
    fn the_defaults_are_the_engine_defaults_and_need_no_flags() {
        let settings = NetworkSettings::default();

        assert_eq!(settings.connect_timeout_ms, 60_000);
        assert_eq!(
            settings.request_defaults().expect("defaults"),
            RequestOptions::default()
        );
        assert!(settings.cli_flags().is_empty());
        assert_eq!(settings.validate(), Ok(()));
    }

    #[test]
    fn an_old_app_json_without_network_gets_the_defaults() {
        let parsed: NetworkSettings =
            serde_json::from_str(r#"{"readTimeoutMs": 5000}"#).expect("json");

        assert_eq!(parsed.read_timeout_ms, 5000);
        assert_eq!(parsed.connect_timeout_ms, 60_000);
        assert_eq!(parsed.proxy, ProxyMode::Environment);
    }

    #[test]
    fn changed_values_become_request_options_and_cli_flags() {
        let settings = NetworkSettings {
            connect_timeout_ms: 2_000,
            read_timeout_ms: 30_000,
            max_redirects: 3,
            ..manual("http://proxy.test:3128", " localhost, .internal ")
        };

        let options = settings.request_defaults().expect("options");

        assert_eq!(options.connection_timeout, Duration::from_secs(2));
        assert_eq!(options.read_timeout, Duration::from_secs(30));
        assert_eq!(options.max_redirects, 3);
        assert!(options.proxy.is_some());
        assert_eq!(
            settings.cli_flags(),
            [
                "--connect-timeout",
                "2000",
                "--socket-timeout",
                "30000",
                "--max-redirects",
                "3",
                "--proxy",
                "http://proxy.test:3128",
                "--no-proxy",
                "localhost, .internal"
            ]
        );
    }

    #[test]
    fn no_proxy_mode_goes_direct_and_reads_as_no_proxy_star() {
        let settings = NetworkSettings {
            proxy: ProxyMode::None,
            ..NetworkSettings::default()
        };

        let options = settings.request_defaults().expect("options");

        assert_eq!(options.proxy.as_deref(), Some(&ProxyConfig::none()));
        assert_eq!(settings.cli_flags(), ["--no-proxy", "*"]);
    }

    #[test]
    fn invalid_values_and_proxy_credentials_are_refused_by_field() {
        let field = |settings: NetworkSettings| settings.validate().expect_err("invalid").kind;
        let zero = NetworkSettings {
            read_timeout_ms: 0,
            ..NetworkSettings::default()
        };
        let many = NetworkSettings {
            max_redirects: 101,
            ..NetworkSettings::default()
        };

        assert_eq!(field(zero), "usage.invalid_read_timeout");
        assert_eq!(field(many), "usage.invalid_max_redirects");
        assert_eq!(
            field(manual("http://user:secret@proxy.test:1", "")),
            "usage.invalid_proxy"
        );
        assert_eq!(
            field(manual("socks5://proxy.test:1", "")),
            "usage.invalid_proxy"
        );
        assert_eq!(field(manual("", "")), "usage.invalid_proxy");
        let message = manual("http://user:secret@p:1", "")
            .validate()
            .expect_err("x")
            .message;
        assert!(!message.contains("secret"), "{message}");
    }

    #[test]
    fn a_stored_url_is_ignored_unless_the_mode_is_manual() {
        let settings = NetworkSettings {
            proxy: ProxyMode::Environment,
            proxy_url: "socks5://kept-for-later".to_owned(),
            ..NetworkSettings::default()
        };

        assert_eq!(settings.validate(), Ok(()));
        assert!(settings.cli_flags().is_empty());
    }

    #[test]
    fn a_kept_url_with_credentials_is_refused_in_every_mode() {
        for proxy in [ProxyMode::Environment, ProxyMode::None] {
            let settings = NetworkSettings {
                proxy,
                ..manual("http://user:secret@proxy.test:1", "")
            };

            let error = settings.validate().expect_err("credentials");

            assert_eq!(error.kind, "usage.invalid_proxy");
            assert!(!error.message.contains("secret"), "{}", error.message);
        }
    }
}
