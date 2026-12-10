//! App-wide settings, About and the native menu's recent folders (M4-01, concept §6.9).

use std::path::Path;
use std::process::Command;

use semver::Version;
use serde::{Deserialize, Deserializer, Serialize};
use tauri::{AppHandle, State};

use crate::dto::CommandError;
use crate::menu::{self, RecentFolder, RecentFolders};
use crate::network::NetworkSettings;
use crate::quit::UnsavedEdits;
use crate::settings::{self, AppSettings};
use crate::state::AppState;

/// The `ijhttp` version this release was verified against (`conformance/README.md`).
pub const CONFORMANCE_BASELINE: &str = "2025.2";

const REPOSITORY: &str = "https://github.com/konradmichalik/relay";

/// The fixed pages of the repository the app links to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Page {
    Repository,
    Docs,
    Changelog,
    Issues,
    License,
}

/// The only pages the app opens in the browser; the webview names one, never a URL, so it cannot
/// open arbitrary addresses or files through this command. A release is named by its app version
/// (`{ "release": "0.2.0" }`), parsed as semver, so only `releases/tag/app-v<version>` can result.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Link {
    Page(Page),
    Release {
        #[serde(deserialize_with = "semver")]
        release: Version,
    },
}

fn semver<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Version, D::Error> {
    let text = String::deserialize(deserializer)?;
    Version::parse(&text).map_err(serde::de::Error::custom)
}

impl Link {
    /// A pre-release or build version is refused: the update check never reports one.
    pub fn url(&self) -> Result<String, CommandError> {
        match self {
            Self::Page(page) => Ok(page.url()),
            Self::Release { release } if release.pre.is_empty() && release.build.is_empty() => {
                Ok(format!("{REPOSITORY}/releases/tag/app-v{release}"))
            }
            Self::Release { release } => Err(CommandError::new(
                "app.open_link",
                format!("{release} is not a released app version"),
            )),
        }
    }
}

impl Page {
    pub fn url(self) -> String {
        let path = match self {
            Self::Repository => "",
            Self::Docs => "/tree/main/docs",
            Self::Changelog => "/releases",
            Self::Issues => "/issues",
            Self::License => "/blob/main/LICENSE",
        };
        format!("{REPOSITORY}{path}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Links {
    pub repository: String,
    pub docs: String,
    pub changelog: String,
    pub issues: String,
    pub license: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub build: String,
    pub conformance_baseline: String,
    pub links: Links,
}

pub fn app_info_for(version: &str) -> AppInfo {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    AppInfo {
        version: version.to_owned(),
        build: format!(
            "{profile}, {}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        conformance_baseline: CONFORMANCE_BASELINE.to_owned(),
        links: Links {
            repository: Page::Repository.url(),
            docs: Page::Docs.url(),
            changelog: Page::Changelog.url(),
            issues: Page::Issues.url(),
            license: Page::License.url(),
        },
    }
}

#[tauri::command]
pub async fn app_info(app: AppHandle) -> AppInfo {
    app_info_for(&app.package_info().version.to_string())
}

#[tauri::command]
pub async fn app_settings(state: State<'_, AppState>) -> Result<AppSettings, CommandError> {
    Ok(settings::load(&settings::app_settings_path(
        state.data_dir(),
    )))
}

/// Stores the settings and rebuilds the native menu in the chosen language; the webview reloads
/// itself to pick up the same language.
#[tauri::command]
pub async fn save_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), CommandError> {
    let path = settings::app_settings_path(state.data_dir());
    let settings = settings.keeping_record_of(&settings::load(&path));
    settings::save(&path, &settings).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", path.display()),
        )
    })?;
    refresh_menu(&app)
}

/// Settings › Network as stored in `app.json`, the defaults when nothing is stored.
#[tauri::command]
pub async fn network_settings(state: State<'_, AppState>) -> Result<NetworkSettings, CommandError> {
    Ok(network_settings_in(state.data_dir()))
}

/// Validates and stores Settings › Network; the next run and send use it. Rejects with
/// `usage.invalid_connect_timeout`, `usage.invalid_read_timeout`, `usage.invalid_max_redirects`
/// or `usage.invalid_proxy`.
#[tauri::command]
pub async fn save_network_settings(
    state: State<'_, AppState>,
    settings: NetworkSettings,
) -> Result<(), CommandError> {
    save_network_settings_in(state.data_dir(), settings)
}

pub fn network_settings_in(data_dir: &Path) -> NetworkSettings {
    settings::load::<AppSettings>(&settings::app_settings_path(data_dir)).network
}

fn save_network_settings_in(data_dir: &Path, network: NetworkSettings) -> Result<(), CommandError> {
    network
        .validate()
        .map_err(|error| CommandError::new(error.kind, error.message))?;
    let path = settings::app_settings_path(data_dir);
    let stored: AppSettings = settings::load(&path);
    settings::save(&path, &AppSettings { network, ..stored }).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", path.display()),
        )
    })
}

#[tauri::command]
pub async fn set_recent_folders(
    app: AppHandle,
    recent: State<'_, RecentFolders>,
    folders: Vec<RecentFolder>,
) -> Result<(), CommandError> {
    recent.set(folders);
    refresh_menu(&app)
}

fn refresh_menu(app: &AppHandle) -> Result<(), CommandError> {
    menu::refresh(app).map_err(|error| CommandError::new("app.menu", error.to_string()))
}

/// The view reports whether a tab has unsaved edits, so Quit and closing the window ask first.
// Tauri injects `State` by value into commands.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
pub fn set_unsaved(unsaved_edits: State<'_, UnsavedEdits>, unsaved: bool) {
    unsaved_edits.set(unsaved);
}

/// Quits after the view asked, or when nothing is unsaved.
// Tauri injects `AppHandle` by value into commands.
#[allow(clippy::needless_pass_by_value)]
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub async fn open_link(link: Link) -> Result<(), CommandError> {
    let url = link.url()?;
    let failed = |error: String| CommandError::new("app.open_link", format!("{url}: {error}"));
    let status = tauri::async_runtime::spawn_blocking({
        let url = url.clone();
        move || browser_command(&url).status()
    })
    .await
    .map_err(|error| failed(error.to_string()))?
    .map_err(|error| failed(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(failed(status.to_string()))
    }
}

/// The platform's own opener hands the URL to the default browser; no plugin needed.
fn browser_command(url: &str) -> Command {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut command = Command::new(program);
    command.arg(url);
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::ProxyMode;
    use crate::settings::Language;

    #[test]
    fn network_settings_are_validated_and_stored_next_to_the_language() {
        let data = tempfile::tempdir().expect("data");
        let path = settings::app_settings_path(data.path());
        let language = AppSettings {
            language: Language::De,
            ..AppSettings::default()
        };
        settings::save(&path, &language).expect("save");
        let manual = NetworkSettings {
            proxy: ProxyMode::Manual,
            proxy_url: "http://proxy.test:3128".to_owned(),
            ..NetworkSettings::default()
        };
        let with_password = NetworkSettings {
            proxy_url: "http://user:secret@proxy.test:3128".to_owned(),
            ..manual.clone()
        };

        let refused = save_network_settings_in(data.path(), with_password).expect_err("refused");
        save_network_settings_in(data.path(), manual.clone()).expect("saved");

        assert_eq!(refused.kind, "usage.invalid_proxy");
        assert_eq!(network_settings_in(data.path()), manual);
        assert_eq!(settings::load::<AppSettings>(&path).language, Language::De);
        let json = std::fs::read_to_string(&path).expect("read");
        assert!(!json.contains("secret"), "{json}");
    }

    #[test]
    fn links_point_into_the_repository() {
        let info = app_info_for("0.1.0");

        assert_eq!(
            info.links.repository,
            "https://github.com/konradmichalik/relay"
        );
        assert_eq!(
            info.links.issues,
            "https://github.com/konradmichalik/relay/issues"
        );
        for url in [&info.links.docs, &info.links.changelog, &info.links.license] {
            assert!(
                url.starts_with("https://github.com/konradmichalik/relay/"),
                "{url}"
            );
        }
        assert_eq!(info.version, "0.1.0");
        assert!(info.build.contains(std::env::consts::ARCH));
    }

    #[test]
    fn the_webview_names_links_and_cannot_pass_a_url() {
        let link: Link = serde_json::from_str("\"changelog\"").expect("known link");
        let url = serde_json::from_str::<Link>("\"https://example.test\"");

        assert_eq!(link, Link::Page(Page::Changelog));
        assert!(url.is_err());
    }

    #[test]
    fn a_release_link_names_a_validated_app_version_never_a_url() {
        let link: Link = serde_json::from_str(r#"{"release": "0.2.0"}"#).expect("release link");
        assert_eq!(
            link.url().expect("url"),
            "https://github.com/konradmichalik/relay/releases/tag/app-v0.2.0"
        );

        for bad in [
            r#"{"release": "https://example.test"}"#,
            r#"{"release": "0.2"}"#,
            r#"{"release": "0.2.0/../../x"}"#,
        ] {
            assert!(serde_json::from_str::<Link>(bad).is_err(), "{bad}");
        }
        for unreleased in [r#"{"release": "0.2.0-rc.1"}"#, r#"{"release": "0.2.0+x"}"#] {
            let link: Link = serde_json::from_str(unreleased).expect("semver");
            assert_eq!(link.url().expect_err(unreleased).kind, "app.open_link");
        }
    }

    #[test]
    fn the_baseline_matches_the_conformance_suite() {
        let readme = include_str!("../../../../conformance/README.md");
        assert!(
            readme.contains(&format!("`ijhttp` {CONFORMANCE_BASELINE}")),
            "conformance/README.md names another ijhttp version"
        );
    }
}
