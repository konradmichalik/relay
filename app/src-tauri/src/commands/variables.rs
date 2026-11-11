use relay_core::curl::{parse_curl, to_http};
use relay_core::runner::{CancelToken, explain_variable as explain};
use tauri::State;

use super::run::{open_workspace, run_options};
use super::workspace::inside_workspace;
use crate::dto::CommandError;
use crate::dto_wave3::{CurlImport, VariableInfo, VariableQuery};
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
    Ok(explanation.map(|info| VariableInfo::new(info, &path, &workspace.root)))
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
