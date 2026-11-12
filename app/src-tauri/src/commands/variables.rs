use relay_core::curl::{parse_curl, to_http};
use relay_core::env::{EnvLines, private_env_target, save_private_value};
use relay_core::runner::{CancelToken, explain_variable as explain, list_variables as list};
use tauri::State;

use super::run::{open_workspace, run_options};
use super::workspace::inside_workspace;
use crate::dto::CommandError;
use crate::dto_states::{PrivateVariable, SavedPrivateVariable};
use crate::dto_wave3::{CurlImport, VariableInfo, VariableListQuery, VariableQuery, relative};
use crate::state::AppState;

/// Value, source and overrides of the `{{…}}` at `offset` of the unsaved text, with the
/// window's globals and the workspace's trust; `None` outside a variable.
#[tauri::command]
pub async fn explain_variable(
    state: State<'_, AppState>,
    query: VariableQuery,
) -> Result<Option<VariableInfo>, CommandError> {
    explain_in(&state, query)
}

pub fn explain_in(
    state: &AppState,
    query: VariableQuery,
) -> Result<Option<VariableInfo>, CommandError> {
    let workspace = open_workspace(state)?;
    let path = inside_workspace(state, &query.path)?;
    let options = run_options(&workspace, query.environment, &CancelToken::default());
    // A run holds the session until it ends; a hover must not wait that long, so globals are
    // left out while one is running.
    let globals = workspace
        .session
        .try_lock()
        .map(|session| session.globals().clone())
        .unwrap_or_default();
    let explanation = explain(&options, &globals, &path, &query.text, query.offset)
        .map_err(|error| CommandError::new(error.kind(), error.to_string()))?;
    Ok(explanation
        .map(|info| VariableInfo::new(info, &path, &workspace.root, &mut EnvLines::default())))
}

/// Writes `name: value` into `environment` of the private env file a send of `path` reads
/// (`relay_core::env::private_env_target`), creating it when missing. The watcher then reports
/// `envChanged`. The value is never logged or part of an error.
#[tauri::command]
pub async fn save_private_variable(
    state: State<'_, AppState>,
    variable: PrivateVariable,
) -> Result<SavedPrivateVariable, CommandError> {
    save_private_in(&state, &variable)
}

pub fn save_private_in(
    state: &AppState,
    variable: &PrivateVariable,
) -> Result<SavedPrivateVariable, CommandError> {
    let workspace = open_workspace(state)?;
    let path = inside_workspace(state, &variable.path)?;
    let target = private_env_target(&path, &workspace.root);
    // The folder must be inside, and an existing file too: it may be a symlink leading out.
    let folder = target.parent().unwrap_or(&workspace.root);
    inside_workspace(state, &folder.display().to_string())?;
    if target.exists() {
        inside_workspace(state, &target.display().to_string())?;
    }
    save_private_value(
        &target,
        &variable.environment,
        &variable.name,
        &variable.value,
    )
    .map_err(|error| CommandError::new(error.kind(), error.to_string()))?;
    Ok(SavedPrivateVariable {
        file: relative(&target, &workspace.root),
    })
}

/// The variables of the selected environment, masked like `explain_variable`, for the command
/// palette. Env files are found from the folder of `path`, or of the workspace root.
#[tauri::command]
pub async fn list_variables(
    state: State<'_, AppState>,
    query: VariableListQuery,
) -> Result<Vec<VariableInfo>, CommandError> {
    list_in(&state, query)
}

pub fn list_in(
    state: &AppState,
    query: VariableListQuery,
) -> Result<Vec<VariableInfo>, CommandError> {
    let workspace = open_workspace(state)?;
    // The file name only anchors the lookup in the root folder; it is never read.
    let path = match &query.path {
        Some(path) => inside_workspace(state, path)?,
        None => workspace.root.join(".relay-palette.http"),
    };
    let options = run_options(&workspace, query.environment, &CancelToken::default());
    let globals = workspace
        .session
        .try_lock()
        .map(|session| session.globals().clone())
        .unwrap_or_default();
    let listed = list(&options, &globals, &path)
        .map_err(|error| CommandError::new(error.kind(), error.to_string()))?;
    let mut lines = EnvLines::default();
    Ok(listed
        .into_iter()
        .map(|info| VariableInfo::new(info, &path, &workspace.root, &mut lines))
        .collect())
}

/// `relay import curl` for a pasted command: the request block, or why it is not a curl command.
#[tauri::command]
pub async fn import_curl(command: String) -> CurlImport {
    convert_curl(&command)
}

pub fn convert_curl(command: &str) -> CurlImport {
    match parse_curl(command.trim()) {
        Ok(request) => CurlImport::Converted {
            ok: true,
            text: to_http(&request),
        },
        Err(error) => CurlImport::Failed {
            ok: false,
            message: error.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::WorkspaceConfig;
    use std::path::Path;

    fn query(path: &Path, text: &str, needle: &str) -> VariableQuery {
        VariableQuery {
            path: path.display().to_string(),
            text: text.to_owned(),
            offset: text.find(needle).expect("needle") + 2,
            environment: None,
        }
    }

    #[test]
    fn env_variables_are_blocked_until_the_workspace_is_trusted() {
        let data = tempfile::tempdir().expect("data");
        let root = tempfile::tempdir().expect("root");
        let root = root.path().canonicalize().expect("canonical");
        let path = root.join("api.http");
        let text = "@id = 7\n\nGET http://h/{{id}}/{{$env.HOME}}\n";
        std::fs::write(&path, text).expect("write");
        let state = AppState::new(data.path().to_path_buf());
        let workspace = state.switch_workspace(&root);

        let inline = explain_in(&state, query(&path, text, "{{id}}"))
            .expect("explained")
            .expect("variable");
        let blocked = explain_in(&state, query(&path, text, "{{$env"))
            .expect("explained")
            .expect("variable");
        workspace
            .update_config(|config| WorkspaceConfig {
                trusted: true,
                ..config
            })
            .expect("trust");
        let trusted = explain_in(&state, query(&path, text, "{{$env"))
            .expect("explained")
            .expect("variable");

        let source = inline.source.expect("source");
        assert_eq!(
            (source.file.as_deref(), source.line),
            (Some("api.http"), Some(1))
        );
        assert!(blocked.blocked_by_trust);
        assert!(!trusted.blocked_by_trust);
        assert_eq!(trusted.value.as_deref(), Some("***"));
    }

    fn variable(path: &Path, name: &str) -> PrivateVariable {
        PrivateVariable {
            path: path.display().to_string(),
            environment: "local".to_owned(),
            name: name.to_owned(),
            value: "secret-value-1".to_owned(),
        }
    }

    #[test]
    fn a_private_value_goes_next_to_the_nearest_public_env_file() {
        let data = tempfile::tempdir().expect("data");
        let root = tempfile::tempdir().expect("root");
        let root = root.path().canonicalize().expect("canonical");
        std::fs::create_dir(root.join(".git")).expect("repository");
        std::fs::create_dir_all(root.join("api/books")).expect("dirs");
        std::fs::write(root.join("api/http-client.env.json"), "{}").expect("public");
        let path = root.join("api/books/list.http");
        std::fs::write(&path, "GET http://h/{{token}}\n").expect("http");
        let state = AppState::new(data.path().to_path_buf());
        state.switch_workspace(&root);

        let saved = save_private_in(&state, &variable(&path, "token")).expect("saved");
        let unnamed = save_private_in(&state, &variable(&path, "{{x}}")).expect_err("name");

        assert_eq!(saved.file, "api/http-client.private.env.json");
        let written = std::fs::read_to_string(root.join(&saved.file)).expect("read");
        assert_eq!(
            written,
            "{\n  \"local\": {\n    \"token\": \"secret-value-1\"\n  }\n}\n"
        );
        assert_eq!(unnamed.kind, "usage.invalid_variable_name");
    }

    #[test]
    fn private_values_stay_inside_the_open_folder() {
        let data = tempfile::tempdir().expect("data");
        let repo = tempfile::tempdir().expect("repo");
        let repo = repo.path().canonicalize().expect("canonical");
        std::fs::create_dir(repo.join(".git")).expect("repository");
        std::fs::write(repo.join("http-client.env.json"), "{}").expect("public above");
        let root = repo.join("open");
        std::fs::create_dir(&root).expect("open folder");
        let inside = root.join("a.http");
        std::fs::write(&inside, "GET http://h\n").expect("http");
        let outside = repo.join("b.http");
        std::fs::write(&outside, "GET http://h\n").expect("http");
        let state = AppState::new(data.path().to_path_buf());
        state.switch_workspace(&root);

        let above = save_private_in(&state, &variable(&inside, "token")).expect_err("above");
        let elsewhere = save_private_in(&state, &variable(&outside, "token")).expect_err("out");

        assert_eq!(above.kind, "resolve.path_outside_workspace");
        assert_eq!(elsewhere.kind, "resolve.path_outside_workspace");
        assert!(!repo.join("http-client.private.env.json").exists());
        for error in [above, elsewhere] {
            assert!(
                !error.message.contains("secret-value-1"),
                "{}",
                error.message
            );
        }
    }

    #[test]
    fn the_palette_lists_the_environment_from_the_root_or_a_file_with_private_values_masked() {
        let data = tempfile::tempdir().expect("data");
        let root = tempfile::tempdir().expect("root");
        let root = root.path().canonicalize().expect("canonical");
        std::fs::create_dir(root.join("nested")).expect("nested");
        // Env lookup climbs up to the repository root, as a Send does.
        std::fs::create_dir(root.join(".git")).expect("git");
        std::fs::write(
            root.join("http-client.env.json"),
            r#"{"local": {"host": "h.example"}}"#,
        )
        .expect("public");
        std::fs::write(
            root.join("nested/http-client.private.env.json"),
            r#"{"local": {"token": "s3cret"}}"#,
        )
        .expect("private");
        std::fs::write(root.join("nested/api.http"), "GET http://x\n").expect("file");
        let state = AppState::new(data.path().to_path_buf());
        state.switch_workspace(&root);
        let query = |path: Option<String>| VariableListQuery {
            path,
            environment: Some("local".to_owned()),
        };

        let from_root = list_in(&state, query(None)).expect("listed");
        let nested = root.join("nested/api.http").display().to_string();
        let from_file = list_in(&state, query(Some(nested))).expect("listed");

        let names = |list: &[VariableInfo]| {
            list.iter()
                .map(|info| (info.name.clone(), info.value.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&from_root),
            [("host".to_owned(), Some("h.example".to_owned()))]
        );
        assert_eq!(
            names(&from_file),
            [
                ("host".to_owned(), Some("h.example".to_owned())),
                ("token".to_owned(), Some("***".to_owned()))
            ]
        );
        let source = from_file[1].source.as_ref().expect("source");
        assert_eq!(
            source.file.as_deref(),
            Some("nested/http-client.private.env.json")
        );
    }

    #[test]
    fn a_curl_command_becomes_a_request_and_anything_else_a_message() {
        let converted = convert_curl("curl -X POST https://h.example/items -H 'X-A: 1' -d 'x=1'");
        let CurlImport::Converted { ok: true, text } = converted else {
            panic!("converted expected, got {converted:?}");
        };
        assert!(text.contains("POST https://h.example/items\n"), "{text}");
        assert!(text.contains("X-A: 1\n"), "{text}");
        assert!(matches!(
            convert_curl("wget http://h"),
            CurlImport::Failed { ok: false, .. }
        ));
    }
}
