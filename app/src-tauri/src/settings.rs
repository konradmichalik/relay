//! Settings kept in the app data folder, never in a repository: per-workspace trust and settings
//! (concept §12.1, §6.3) in `workspaces/<root key>.json`, the same hashed key as the history
//! folder, and the app-wide settings the native side needs in `app.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use relay_core::paths::replace_file;
use relay_core::resolve::AllowEnv;
use relay_core::runner::{ProductionPattern, RunOptions};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::dto_spec::OperationRef;
use crate::network::NetworkSettings;
use crate::updates::UpdateCheckRecord;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceConfig {
    /// Trusted workspaces may read `$env.*` and files outside the workspace root.
    pub trusted: bool,
    /// `None` means the default pattern `prod|production|live`.
    pub production_pattern: Option<String>,
    /// Specs added by URL (concept §7.2), in the order they were added; the cached copies live
    /// in `specs/<root key>/`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remote_specs: Vec<RemoteSpec>,
    /// The operation chosen for an ambiguous request, by `<relative file>#<key>`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub operation_choices: BTreeMap<String, OperationRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSpec {
    pub url: String,
    /// When the cached copy was fetched, in milliseconds since the epoch.
    pub loaded_at: Option<u64>,
}

impl WorkspaceConfig {
    /// The stored pattern, or the default when none is stored or it no longer parses.
    pub fn production_pattern(&self) -> ProductionPattern {
        self.production_pattern
            .as_deref()
            .and_then(|pattern| ProductionPattern::parse(pattern).ok())
            .unwrap_or_default()
    }

    /// Trust widens what a run may read; untrusted keeps the defaults of `relay run`.
    pub fn apply_trust(&self, options: RunOptions) -> RunOptions {
        if !self.trusted {
            return options;
        }
        RunOptions {
            allow_env: AllowEnv::All,
            allow_outside_workspace: true,
            ..options
        }
    }
}

/// Interface language (Settings › General). The native menu is built before the webview loads, so
/// the choice is stored here and not only in the webview's storage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    #[default]
    System,
    En,
    De,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub language: Language,
    /// Settings › General › Check for updates; off until the user opts in (concept §6.9).
    pub check_for_updates: bool,
    /// Written only by the update check; `save_app_settings` keeps the stored one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_check: Option<UpdateCheckRecord>,
    /// Settings › Network; written only by `save_network_settings`.
    pub network: NetworkSettings,
}

impl AppSettings {
    /// The webview sends what the user chose; the update check's record and the network
    /// settings stay as stored, so a language change neither resets the daily limit nor the
    /// network settings, which have their own command.
    pub fn keeping_record_of(self, stored: &Self) -> Self {
        Self {
            update_check: stored.update_check.clone(),
            network: stored.network.clone(),
            ..self
        }
    }
}

pub fn config_path(data_dir: &Path, root_key: &str) -> PathBuf {
    data_dir.join("workspaces").join(format!("{root_key}.json"))
}

pub fn app_settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("app.json")
}

/// A missing or unreadable file means the defaults: an untrusted workspace, the system language.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize>(path: &Path, config: &T) -> std::io::Result<()> {
    let invalid = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a file path");
    let dir = path.parent().ok_or_else(invalid)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(invalid)?;
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(config).map_err(std::io::Error::other)?;
    replace_file(dir, name, &json).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_config_loads_back_and_a_missing_one_is_untrusted() {
        let data = tempfile::tempdir().expect("data");
        let path = config_path(data.path(), "0123456789abcdef");
        assert_eq!(load::<WorkspaceConfig>(&path), WorkspaceConfig::default());
        let config = WorkspaceConfig {
            trusted: true,
            production_pattern: Some("customer-a|prd".to_owned()),
            ..WorkspaceConfig::default()
        };

        save(&path, &config).expect("save");

        assert_eq!(load::<WorkspaceConfig>(&path), config);
        assert!(path.ends_with("workspaces/0123456789abcdef.json"));
    }

    #[test]
    fn a_corrupt_file_falls_back_to_the_defaults() {
        let data = tempfile::tempdir().expect("data");
        let path = config_path(data.path(), "key");
        std::fs::create_dir_all(path.parent().expect("dir")).expect("mkdir");
        std::fs::write(&path, "{not json").expect("write");

        assert_eq!(load::<WorkspaceConfig>(&path), WorkspaceConfig::default());
    }

    #[test]
    fn app_settings_round_trip_and_default_to_the_system_language() {
        let data = tempfile::tempdir().expect("data");
        let path = app_settings_path(data.path());
        assert_eq!(load::<AppSettings>(&path).language, Language::System);

        save(
            &path,
            &AppSettings {
                language: Language::De,
                ..AppSettings::default()
            },
        )
        .expect("save");

        assert_eq!(load::<AppSettings>(&path).language, Language::De);
        let json = std::fs::read_to_string(&path).expect("read");
        assert!(json.contains("\"language\": \"de\""), "{json}");
    }

    #[test]
    fn the_update_check_is_off_by_default_and_a_save_keeps_its_record() {
        let old: AppSettings = serde_json::from_str(r#"{"language": "en"}"#).expect("json");
        let stored = AppSettings {
            check_for_updates: true,
            update_check: Some(UpdateCheckRecord {
                attempted_at: 7,
                succeeded_at: Some(7),
                latest_version: Some("0.2.0".to_owned()),
            }),
            ..AppSettings::default()
        };
        let incoming: AppSettings =
            serde_json::from_str(r#"{"language": "de", "checkForUpdates": false}"#).expect("json");

        let saved = incoming.keeping_record_of(&stored);

        assert!(!old.check_for_updates);
        assert_eq!(saved.language, Language::De);
        assert!(!saved.check_for_updates);
        assert_eq!(saved.update_check, stored.update_check);
    }

    #[test]
    fn a_language_save_keeps_the_stored_network_settings() {
        let stored = AppSettings {
            network: NetworkSettings {
                read_timeout_ms: 5_000,
                ..NetworkSettings::default()
            },
            ..AppSettings::default()
        };
        let incoming: AppSettings = serde_json::from_str(r#"{"language": "de"}"#).expect("json");

        let saved = incoming.keeping_record_of(&stored);

        assert_eq!(saved.network.read_timeout_ms, 5_000);
    }

    #[test]
    fn trust_opens_env_and_outside_paths_only_when_trusted() {
        let options = RunOptions::new(PathBuf::from("/w"));
        let untrusted = WorkspaceConfig::default().apply_trust(options.clone());
        let trusted = WorkspaceConfig {
            trusted: true,
            ..WorkspaceConfig::default()
        }
        .apply_trust(options);

        assert_eq!(untrusted.allow_env, AllowEnv::None);
        assert!(!untrusted.allow_outside_workspace);
        assert_eq!(trusted.allow_env, AllowEnv::All);
        assert!(trusted.allow_outside_workspace);
    }

    #[test]
    fn the_stored_pattern_replaces_the_default() {
        let custom = WorkspaceConfig {
            production_pattern: Some("customer-a".to_owned()),
            ..WorkspaceConfig::default()
        }
        .production_pattern();
        let default = WorkspaceConfig::default().production_pattern();

        assert!(custom.matches("customer-a"));
        assert!(!custom.matches("production"));
        assert!(default.matches("production"));
    }
}
