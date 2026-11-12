//! Workspace trust (M2-15) and settings (M2-07), stored per workspace in the app data folder.

use std::path::PathBuf;

use relay_core::runner::{DEFAULT_PRODUCTION_PATTERN, ProductionPattern, trust_needs as needs};
use relay_core::workspace::scan;
use tauri::State;

use super::run::open_workspace;
use crate::dto::CommandError;
use crate::dto_wave3::{TrustNeeds, WorkspaceSettings};
use crate::settings::WorkspaceConfig;
use crate::state::{AppState, WorkspaceState, lock};

/// The open folder's trust and what trusting it would unlock.
#[tauri::command]
pub async fn trust_needs(state: State<'_, AppState>) -> Result<TrustNeeds, CommandError> {
    let workspace = open_workspace(&state)?;
    let files: Vec<PathBuf> = scan(&workspace.root)
        .files
        .into_iter()
        .map(|file| file.path)
        .collect();
    let found = needs(&files);
    Ok(TrustNeeds {
        trusted: lock(&workspace.config).trusted,
        env_names: found.env_names,
        outside_paths: found.outside_paths,
    })
}

/// Trust decides whether spec `$ref`s may leave the workspace, so the specs are read again.
#[tauri::command]
pub async fn set_trust(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    trusted: bool,
) -> Result<(), CommandError> {
    let workspace = open_workspace(&state)?;
    store(&workspace, |config| WorkspaceConfig { trusted, ..config })?;
    super::spec::reindex(&app, &workspace);
    Ok(())
}

#[tauri::command]
pub async fn workspace_settings(
    state: State<'_, AppState>,
) -> Result<WorkspaceSettings, CommandError> {
    let workspace = open_workspace(&state)?;
    Ok(settings_of(&workspace))
}

pub fn settings_of(workspace: &WorkspaceState) -> WorkspaceSettings {
    WorkspaceSettings {
        production_pattern: lock(&workspace.config)
            .production_pattern
            .clone()
            .unwrap_or_else(|| DEFAULT_PRODUCTION_PATTERN.to_owned()),
    }
}

/// Rejects a pattern [`ProductionPattern::parse`] refuses with `usage.invalid_production_pattern`.
#[tauri::command]
pub async fn save_workspace_settings(
    state: State<'_, AppState>,
    settings: WorkspaceSettings,
) -> Result<(), CommandError> {
    let workspace = open_workspace(&state)?;
    save_settings(&workspace, settings)
}

pub fn save_settings(
    workspace: &WorkspaceState,
    settings: WorkspaceSettings,
) -> Result<(), CommandError> {
    ProductionPattern::parse(&settings.production_pattern)
        .map_err(|message| CommandError::new("usage.invalid_production_pattern", message))?;
    store(workspace, |config| WorkspaceConfig {
        production_pattern: Some(settings.production_pattern),
        ..config
    })
}

fn store(
    workspace: &WorkspaceState,
    change: impl FnOnce(WorkspaceConfig) -> WorkspaceConfig,
) -> Result<(), CommandError> {
    workspace.update_config(change).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", workspace.config_path.display()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::run::production_guard;
    use std::path::Path;

    fn settings(pattern: &str) -> WorkspaceSettings {
        WorkspaceSettings {
            production_pattern: pattern.to_owned(),
        }
    }

    #[test]
    fn settings_round_trip_and_invalid_patterns_are_refused() {
        let data = tempfile::tempdir().expect("data");
        let state = AppState::new(data.path().to_path_buf());
        let workspace = state.switch_workspace(Path::new("/work/a"));
        assert_eq!(settings_of(&workspace), settings("prod|production|live"));

        save_settings(&workspace, settings("customer-a|prd")).expect("saved");
        let refused = save_settings(&workspace, settings("prod||live")).expect_err("invalid");
        let empty = save_settings(&workspace, settings("")).expect_err("empty");

        assert_eq!(refused.kind, "usage.invalid_production_pattern");
        assert_eq!(empty.kind, "usage.invalid_production_pattern");
        let reopened =
            AppState::new(data.path().to_path_buf()).switch_workspace(Path::new("/work/a"));
        assert_eq!(settings_of(&reopened), settings("customer-a|prd"));
    }

    #[test]
    fn the_guard_uses_the_workspace_pattern() {
        let data = tempfile::tempdir().expect("data");
        let state = AppState::new(data.path().to_path_buf());
        let workspace = state.switch_workspace(Path::new("/work/a"));
        save_settings(&workspace, settings("customer-a")).expect("saved");
        let pattern = lock(&workspace.config).production_pattern();
        let post = || vec!["POST".to_owned()];

        assert!(production_guard(Some("customer-a"), &pattern, post(), false).is_some());
        assert!(production_guard(Some("production"), &pattern, post(), false).is_none());
    }

    #[test]
    fn setting_trust_keeps_the_pattern() {
        let data = tempfile::tempdir().expect("data");
        let state = AppState::new(data.path().to_path_buf());
        let workspace = state.switch_workspace(Path::new("/work/a"));
        save_settings(&workspace, settings("prd")).expect("saved");

        store(&workspace, |config| WorkspaceConfig {
            trusted: true,
            ..config
        })
        .expect("trusted");

        let config = lock(&workspace.config).clone();
        assert!(config.trusted);
        assert_eq!(config.production_pattern.as_deref(), Some("prd"));
    }
}
