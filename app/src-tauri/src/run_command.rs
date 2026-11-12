//! The `relay run` command line equivalent to a run from the app (concept §8): paths relative
//! to the workspace root, the environment, `--bail`, `--yes` after a confirmed production run,
//! the trust flags a trusted workspace grants the run implicitly and the network flags of
//! Settings › Network that differ from the defaults.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use relay_core::runner::TrustNeeds;

use crate::network::NetworkSettings;

pub struct RunCommand<'a> {
    pub root: &'a Path,
    pub paths: &'a [PathBuf],
    pub environment: Option<&'a str>,
    pub bail: bool,
    pub confirmed_production: bool,
    /// What the planned files need from trust; `None` when the workspace is not trusted, so the
    /// command gets no trust flags, as the run got no trust.
    pub trust: Option<&'a TrustNeeds>,
    pub network: &'a NetworkSettings,
}

impl RunCommand<'_> {
    pub fn render(&self) -> String {
        let mut words: Vec<String> = vec!["relay".to_owned(), "run".to_owned()];
        words.extend(self.paths.iter().map(|path| relative(path, self.root)));
        if let Some(environment) = self.environment {
            words.extend(["--env".to_owned(), environment.to_owned()]);
        }
        if self.bail {
            words.push("--bail".to_owned());
        }
        if self.confirmed_production {
            words.push("--yes".to_owned());
        }
        if let Some(needs) = self.trust {
            if !needs.env_names.is_empty() {
                words.extend(["--allow-env".to_owned(), needs.env_names.join(",")]);
            }
            if !needs.outside_paths.is_empty() {
                words.push("--allow-outside-workspace".to_owned());
            }
        }
        words.extend(self.network.cli_flags());
        words
            .iter()
            .map(|word| quote(word))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// `.` for the root itself, a `/`-separated path below it, the absolute path otherwise.
fn relative(path: &Path, root: &Path) -> String {
    let Ok(below) = path.strip_prefix(root) else {
        return path.display().to_string();
    };
    let parts: Vec<_> = below
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

/// POSIX shell quoting: words of safe characters stay as they are, anything else is put in
/// single quotes, with each `'` written as `'\''`.
pub fn quote(word: &str) -> Cow<'_, str> {
    let safe = |c: char| c.is_ascii_alphanumeric() || "-_./,:=@%+".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        Cow::Borrowed(word)
    } else {
        Cow::Owned(format!("'{}'", word.replace('\'', r"'\''")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    const DEFAULT_NETWORK: &NetworkSettings = &NetworkSettings {
        connect_timeout_ms: 60_000,
        read_timeout_ms: 60_000,
        max_redirects: 10,
        proxy: crate::network::ProxyMode::Environment,
        proxy_url: String::new(),
        no_proxy: String::new(),
    };

    fn command<'a>(paths: &'a [PathBuf], trust: Option<&'a TrustNeeds>) -> RunCommand<'a> {
        RunCommand {
            root: Path::new("/work/api"),
            paths,
            environment: None,
            bail: false,
            confirmed_production: false,
            trust,
            network: DEFAULT_NETWORK,
        }
    }

    #[test]
    fn safe_words_stay_bare_and_others_are_single_quoted() {
        assert_eq!(quote("users/list.http"), "users/list.http");
        assert_eq!(quote("--allow-env"), "--allow-env");
        assert_eq!(quote("my requests.http"), "'my requests.http'");
        assert_eq!(quote("it's.http"), r"'it'\''s.http'");
        assert_eq!(quote("$HOME;rm"), "'$HOME;rm'");
        assert_eq!(quote(""), "''");
    }

    #[test]
    fn paths_are_relative_to_the_root_and_the_root_is_a_dot() {
        let list = paths(&[
            "/work/api",
            "/work/api/users/list.http",
            "/work/api/my folder",
            "/elsewhere/x.http",
        ]);
        assert_eq!(
            command(&list, None).render(),
            "relay run . users/list.http 'my folder' /elsewhere/x.http"
        );
    }

    #[test]
    fn environment_bail_and_confirmation_add_their_flags() {
        let list = paths(&["/work/api/a.http"]);
        let full = RunCommand {
            environment: Some("prod eu"),
            bail: true,
            confirmed_production: true,
            ..command(&list, None)
        };
        assert_eq!(
            full.render(),
            "relay run a.http --env 'prod eu' --bail --yes"
        );
    }

    #[test]
    fn a_trusted_workspace_adds_only_the_trust_flags_the_files_need() {
        let list = paths(&["/work/api"]);
        let both = TrustNeeds {
            env_names: vec!["API_TOKEN".to_owned(), "HOME".to_owned()],
            outside_paths: vec!["../shared/body.json".to_owned()],
        };
        let none = TrustNeeds::default();
        assert_eq!(
            command(&list, Some(&both)).render(),
            "relay run . --allow-env API_TOKEN,HOME --allow-outside-workspace"
        );
        assert_eq!(command(&list, Some(&none)).render(), "relay run .");
        assert_eq!(command(&list, None).render(), "relay run .");
    }

    #[test]
    fn network_settings_add_their_flags_after_the_others() {
        let list = paths(&["/work/api/a.http"]);
        let network = NetworkSettings {
            read_timeout_ms: 5_000,
            proxy: crate::network::ProxyMode::None,
            ..DEFAULT_NETWORK.clone()
        };
        let changed = RunCommand {
            bail: true,
            network: &network,
            ..command(&list, None)
        };
        assert_eq!(
            changed.render(),
            "relay run a.http --bail --socket-timeout 5000 --no-proxy '*'"
        );
    }
}
