//! The variables screen: every name of the active file and environment with its provenance,
//! the reveal of one private value, and clearing the window's globals.

use std::collections::BTreeMap;
use std::path::PathBuf;

use relay_core::env::EnvLines;
use relay_core::runner::{CancelToken, reveal_variable as reveal, variable_overview as overview};
use serde_json::Value;
use tauri::State;

use super::run::{open_workspace, run_options};
use super::workspace::inside_workspace;
use crate::dto::CommandError;
use crate::dto_wave3::{VariableEntry, VariableInfo, VariableOverviewQuery, VariableRevealQuery};
use crate::state::{AppState, WorkspaceState};

/// Every variable the active file can see in `environment`, masked like `explain_variable`,
/// with env file lines.
#[tauri::command]
pub async fn variable_overview(
    state: State<'_, AppState>,
    query: VariableOverviewQuery,
) -> Result<Vec<VariableEntry>, CommandError> {
    overview_in(&state, query)
}

pub fn overview_in(
    state: &AppState,
    query: VariableOverviewQuery,
) -> Result<Vec<VariableEntry>, CommandError> {
    let workspace = open_workspace(state)?;
    let (path, text) = anchor(state, &workspace, query.path, query.text)?;
    let options = run_options(&workspace, query.environment, &CancelToken::default());
    let entries = overview(&options, &globals(&workspace), &path, &text)
        .map_err(|error| CommandError::new(error.kind(), error.to_string()))?;
    let mut lines = EnvLines::default();
    Ok(entries
        .into_iter()
        .map(|entry| VariableEntry {
            info: VariableInfo::new(entry.explanation, &path, &workspace.root, &mut lines),
            used: entry.used,
        })
        .collect())
}

/// The unmasked value of one variable, only ever on the user's explicit reveal. The value is not
/// logged and never part of an error.
#[tauri::command]
pub async fn reveal_variable(
    state: State<'_, AppState>,
    query: VariableRevealQuery,
) -> Result<Option<String>, CommandError> {
    reveal_in(&state, query)
}

pub fn reveal_in(
    state: &AppState,
    query: VariableRevealQuery,
) -> Result<Option<String>, CommandError> {
    let workspace = open_workspace(state)?;
    let (path, text) = anchor(state, &workspace, query.path, query.text)?;
    let options = run_options(&workspace, query.environment, &CancelToken::default());
    reveal(&options, &globals(&workspace), &path, &text, &query.name)
        .map_err(|error| CommandError::new(error.kind(), error.to_string()))
}

/// Forgets the window's `client.global` values. Waits for a run that holds the session, so
/// the run's own globals are cleared too.
#[tauri::command]
pub async fn clear_globals(state: State<'_, AppState>) -> Result<(), CommandError> {
    clear_globals_in(&state)
}

pub fn clear_globals_in(state: &AppState) -> Result<(), CommandError> {
    let workspace = open_workspace(state)?;
    crate::state::lock(&workspace.session).clear_globals();
    Ok(())
}

/// The file a lookup starts from and its text. Without a file, a name in the root anchors env
/// file lookup there; it is never read.
fn anchor(
    state: &AppState,
    workspace: &WorkspaceState,
    path: Option<String>,
    text: Option<String>,
) -> Result<(PathBuf, String), CommandError> {
    Ok(match path {
        Some(path) => (inside_workspace(state, &path)?, text.unwrap_or_default()),
        None => (workspace.root.join(".relay-variables.http"), String::new()),
    })
}

/// A run holds the session until it ends; the screen must not wait that long, so globals are
/// left out while one is running, as for the hover.
fn globals(workspace: &WorkspaceState) -> BTreeMap<String, Value> {
    workspace
        .session
        .try_lock()
        .map(|session| session.globals().clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto_wave3::VariableSourceKind;
    use std::path::Path;

    const TEXT: &str = "@page = 2\n\nGET http://{{host}}/{{page}}/{{token}}/{{missing}}\n";

    fn workspace() -> (tempfile::TempDir, tempfile::TempDir, PathBuf, AppState) {
        let data = tempfile::tempdir().expect("data");
        let dir = tempfile::tempdir().expect("root");
        let root = dir.path().canonicalize().expect("canonical");
        std::fs::write(
            root.join("http-client.env.json"),
            "{\n  \"local\": {\n    \"host\": \"h.example\",\n    \"token\": \"public\"\n  }\n}\n",
        )
        .expect("public");
        std::fs::write(
            root.join("http-client.private.env.json"),
            "{\n  \"local\": {\n    \"token\": \"s3cret-value\"\n  }\n}\n",
        )
        .expect("private");
        std::fs::write(root.join("api.http"), TEXT).expect("http");
        let state = AppState::new(data.path().to_path_buf());
        state.switch_workspace(&root);
        (data, dir, root, state)
    }

    fn query(path: &Path) -> VariableOverviewQuery {
        VariableOverviewQuery {
            path: Some(path.display().to_string()),
            text: Some(TEXT.to_owned()),
            environment: Some("local".to_owned()),
        }
    }

    #[test]
    fn an_env_file_in_a_subfolder_anchors_the_lookup_without_an_open_file() {
        let (_data, _dir, root, state) = workspace();
        let folder = root.join("tests/http");
        std::fs::create_dir_all(&folder).expect("folder");
        let env = folder.join("http-client.env.json");
        std::fs::write(&env, "{\"local\": {\"stage_host\": \"s.example\"}}\n").expect("env");

        let entries = overview_in(
            &state,
            VariableOverviewQuery {
                path: Some(env.display().to_string()),
                text: None,
                environment: Some("local".to_owned()),
            },
        )
        .expect("listed");

        let host = entries
            .iter()
            .find(|e| e.info.name == "stage_host")
            .expect("the variable of the clicked file is listed");
        let source = host.info.source.as_ref().expect("source");
        assert_eq!(
            source.file.as_deref(),
            Some("tests/http/http-client.env.json")
        );
        assert!(
            entries.iter().all(|e| e.info.name != "token"),
            "the root's files are not read"
        );
    }

    #[test]
    fn the_overview_carries_env_lines_usage_and_masks_private_values() {
        let (_data, _dir, root, state) = workspace();

        let entries = overview_in(&state, query(&root.join("api.http"))).expect("listed");

        let entry = |name: &str| {
            entries
                .iter()
                .find(|e| e.info.name == name)
                .unwrap_or_else(|| panic!("{name} listed"))
        };
        let token = entry("token");
        assert_eq!(token.info.value.as_deref(), Some("***"));
        let source = token.info.source.as_ref().expect("source");
        assert_eq!(
            (source.kind, source.file.as_deref(), source.line),
            (
                VariableSourceKind::PrivateEnv,
                Some("http-client.private.env.json"),
                Some(3)
            )
        );
        assert_eq!(token.info.overrides[0].line, Some(4));
        assert!(token.used);
        assert_eq!(
            entry("page").info.source.as_ref().and_then(|s| s.line),
            Some(1)
        );
        assert!(entry("missing").info.source.is_none());
        let json = serde_json::to_string(&entries).expect("json");
        assert!(!json.contains("s3cret-value"), "{json}");
        assert!(json.contains("\"used\":true"), "{json}");
    }

    #[test]
    fn a_reveal_returns_one_value_and_clearing_globals_empties_the_session() {
        let (_data, _dir, root, state) = workspace();
        let reveal = |name: &str| {
            reveal_in(
                &state,
                VariableRevealQuery {
                    path: Some(root.join("api.http").display().to_string()),
                    text: Some(TEXT.to_owned()),
                    environment: Some("local".to_owned()),
                    name: name.to_owned(),
                },
            )
            .expect("revealed")
        };

        assert_eq!(reveal("token").as_deref(), Some("s3cret-value"));
        assert_eq!(reveal("missing"), None);
        clear_globals_in(&state).expect("cleared");
        let outside = VariableOverviewQuery {
            path: Some("/etc/hosts".to_owned()),
            ..query(&root)
        };
        assert_eq!(
            overview_in(&state, outside).expect_err("outside").kind,
            "resolve.path_outside_workspace"
        );
    }
}
