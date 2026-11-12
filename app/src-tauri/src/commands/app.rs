//! App-wide settings, About and the native menu's recent folders (M4-01, concept §6.9).

use std::process::Command;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::dto::CommandError;
use crate::menu::{self, RecentFolder, RecentFolders};
use crate::settings::{self, AppSettings};
use crate::state::AppState;

/// The `ijhttp` version this release was verified against (`conformance/README.md`).
pub const CONFORMANCE_BASELINE: &str = "2025.2";

const REPOSITORY: &str = "https://github.com/konradmichalik/relay";

/// The only pages the app opens in the browser; the webview names one, never a URL, so it cannot
/// open arbitrary addresses or files through this command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Link {
    Repository,
    Docs,
    Changelog,
    Issues,
    License,
}

impl Link {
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
            repository: Link::Repository.url(),
            docs: Link::Docs.url(),
            changelog: Link::Changelog.url(),
            issues: Link::Issues.url(),
            license: Link::License.url(),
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

#[tauri::command]
pub async fn open_link(link: Link) -> Result<(), CommandError> {
    let url = link.url();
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

        assert_eq!(link, Link::Changelog);
        assert!(url.is_err());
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
