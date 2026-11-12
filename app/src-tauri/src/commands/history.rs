use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::body_protocol::{BodyRef, lookup};
use crate::dto::{CommandError, History};
use crate::dto_states::BodySource;
use crate::state::AppState;

/// The stored responses of the request with result id `key`, oldest first.
#[tauri::command]
pub async fn history(state: State<'_, AppState>, key: String) -> Result<History, CommandError> {
    let workspace = state
        .workspace()
        .ok_or_else(|| CommandError::new("usage.no_workspace", "no workspace is open"))?;
    let listed = workspace
        .history
        .list(&key)
        .map_err(|error| CommandError::new("history.unreadable", error.to_string()))?;
    Ok(oldest_first(key, listed))
}

/// Writes the body of a run request or a history entry, as the view shows it (masked), to a
/// path the user picks in the save dialog; `None` when cancelled. The path may be anywhere:
/// the user chose it.
#[tauri::command]
pub async fn save_body(
    app: AppHandle,
    state: State<'_, AppState>,
    source: BodySource,
    suggested_name: String,
) -> Result<Option<String>, CommandError> {
    let bytes = stored_body(&state, source)?;
    // Blocking is fine: async commands run off the main thread, which shows the dialog.
    let picked = app
        .dialog()
        .file()
        .set_file_name(&suggested_name)
        .blocking_save_file()
        .and_then(|path| path.into_path().ok());
    let Some(path) = picked else {
        return Ok(None);
    };
    std::fs::write(&path, bytes).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", path.display()),
        )
    })?;
    Ok(Some(path.display().to_string()))
}

pub fn stored_body(state: &AppState, source: BodySource) -> Result<Vec<u8>, CommandError> {
    let reference = match source {
        BodySource::Run { run_id, request_id } => BodyRef::Run { run_id, request_id },
        BodySource::History {
            history_key,
            entry_id,
        } => BodyRef::History {
            entry_id,
            key: history_key,
        },
    };
    lookup(state, reference)
        .map(|body| body.bytes)
        .ok_or_else(|| CommandError::new("usage.unknown_body", "the body is no longer stored"))
}

/// Settings › Privacy: removes the stored responses of every request of the open folder.
#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>) -> Result<(), CommandError> {
    clear(&state)
}

pub fn clear(state: &AppState) -> Result<(), CommandError> {
    let workspace = state
        .workspace()
        .ok_or_else(|| CommandError::new("usage.no_workspace", "no workspace is open"))?;
    workspace
        .history
        .clear_all()
        .map_err(|error| CommandError::new("history.unwritable", error.to_string()))
}

/// The core lists newest first (position 1); the view counts the newest as `m / m`.
pub fn oldest_first(key: String, listed: Vec<relay_core::history::Listed>) -> History {
    let mut entries: Vec<_> = listed.into_iter().map(|listed| listed.entry).collect();
    entries.reverse();
    History { key, entries }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use relay_core::history::{HistoryStore, Record};

    use super::*;

    fn record(url: &str) -> Record {
        Record {
            timestamp: SystemTime::UNIX_EPOCH + Duration::from_secs(1),
            environment: None,
            method: "GET".to_owned(),
            url: url.to_owned(),
            status: Some(200),
            duration: None,
            size_bytes: None,
            headers: Vec::new(),
            body: Vec::new(),
            checks: Vec::new(),
            error: None,
            redirects: Vec::new(),
        }
    }

    #[test]
    fn the_newest_entry_is_last() {
        let temp = tempfile::tempdir().expect("tempdir");
        let store = HistoryStore::new(temp.path());
        for url in ["http://h/1", "http://h/2", "http://h/3"] {
            store.append("a.http#x", &record(url)).expect("append");
        }

        let history = oldest_first("a.http#x".to_owned(), store.list("a.http#x").expect("list"));

        let urls: Vec<_> = history.entries.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(urls, ["http://h/1", "http://h/2", "http://h/3"]);
    }

    #[test]
    fn clearing_removes_only_the_open_workspace_history() {
        let data = tempfile::tempdir().expect("data");
        let state = AppState::new(data.path().to_path_buf());
        assert_eq!(
            clear(&state).expect_err("no folder").kind,
            "usage.no_workspace"
        );
        let other = state.switch_workspace(std::path::Path::new("/work/other"));
        other
            .history
            .append("a.http#x", &record("http://h/other"))
            .expect("append");
        let open = state.switch_workspace(std::path::Path::new("/work/open"));
        open.history
            .append("a.http#x", &record("http://h/open"))
            .expect("append");

        clear(&state).expect("cleared");

        assert!(open.history.list("a.http#x").expect("list").is_empty());
        assert_eq!(other.history.list("a.http#x").expect("list").len(), 1);
    }

    #[test]
    fn bodies_to_save_come_from_runs_and_history() {
        let data = tempfile::tempdir().expect("data");
        let root = tempfile::tempdir().expect("root");
        let state = AppState::new(data.path().to_path_buf());
        let workspace = state.switch_workspace(root.path());
        crate::state::lock(&state.bodies).insert(
            "run-1",
            "a.http#x",
            crate::body_store::Body {
                content_type: None,
                bytes: b"from the run".to_vec(),
            },
        );
        workspace
            .history
            .append(
                "a.http#x",
                &Record {
                    body: b"from history".to_vec(),
                    ..record("http://h/1")
                },
            )
            .expect("append");
        let entry_id = workspace.history.list("a.http#x").expect("list")[0]
            .entry
            .id
            .clone();

        let run = stored_body(
            &state,
            BodySource::Run {
                run_id: "run-1".to_owned(),
                request_id: "a.http#x".to_owned(),
            },
        );
        let history = stored_body(
            &state,
            BodySource::History {
                history_key: "a.http#x".to_owned(),
                entry_id,
            },
        );
        let gone = stored_body(
            &state,
            BodySource::Run {
                run_id: "run-2".to_owned(),
                request_id: "a.http#x".to_owned(),
            },
        );

        assert_eq!(run.expect("run body"), b"from the run");
        assert_eq!(history.expect("history body"), b"from history");
        assert_eq!(gone.expect_err("gone").kind, "usage.unknown_body");
    }
}
