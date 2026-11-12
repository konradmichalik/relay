use relay_core::diff::{ResponseDiff, Side, diff};
use relay_core::history::{HistoryStore, StoredResponse};
use tauri::State;

use crate::dto::CommandError;
use crate::state::AppState;

/// The "Diff" response tab: history entry `current_id` of `key` compared with the older entry
/// `base_id`, both as stored (masked, bodies cut above the history limit).
#[tauri::command]
pub async fn diff_history(
    state: State<'_, AppState>,
    key: String,
    current_id: String,
    base_id: String,
) -> Result<ResponseDiff, CommandError> {
    let workspace = state
        .workspace()
        .ok_or_else(|| CommandError::new("usage.no_workspace", "no workspace is open"))?;
    compare(&workspace.history, &key, &current_id, &base_id)
}

fn compare(
    history: &HistoryStore,
    key: &str,
    current_id: &str,
    base_id: &str,
) -> Result<ResponseDiff, CommandError> {
    let current = stored(history, key, current_id)?;
    let base = stored(history, key, base_id)?;
    Ok(diff(&Side::from(&base), &Side::from(&current)))
}

fn stored(history: &HistoryStore, key: &str, id: &str) -> Result<StoredResponse, CommandError> {
    let unreadable =
        |error: std::io::Error| CommandError::new("history.unreadable", error.to_string());
    let gone = || CommandError::new("usage.unknown_body", "the response is no longer stored");
    let entry = history
        .list(key)
        .map_err(unreadable)?
        .into_iter()
        .find(|listed| listed.entry.id == id)
        .ok_or_else(gone)?
        .entry;
    let body = history
        .body(key, id)
        .map_err(unreadable)?
        .ok_or_else(gone)?;
    Ok(StoredResponse { entry, body })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use relay_core::diff::BodyDiff;
    use relay_core::history::Record;

    use super::*;

    fn record(status: u16, body: &str) -> Record {
        Record {
            timestamp: SystemTime::UNIX_EPOCH + Duration::from_secs(1),
            environment: None,
            method: "GET".to_owned(),
            url: "http://h/books".to_owned(),
            status: Some(status),
            duration: None,
            size_bytes: Some(body.len()),
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: body.as_bytes().to_vec(),
            checks: Vec::new(),
            error: None,
            redirects: Vec::new(),
        }
    }

    #[test]
    fn compares_two_stored_entries() {
        let temp = tempfile::tempdir().expect("tempdir");
        let store = HistoryStore::new(temp.path());
        store
            .append("a.http#x", &record(200, r#"{"n":1}"#))
            .expect("append");
        store
            .append("a.http#x", &record(404, r#"{"n":2}"#))
            .expect("append");
        let ids: Vec<_> = store
            .list("a.http#x")
            .expect("list")
            .into_iter()
            .map(|listed| listed.entry.id)
            .collect();

        let diff = compare(&store, "a.http#x", &ids[0], &ids[1]).expect("diff");

        assert_eq!(
            (diff.status.before, diff.status.after),
            (Some(200), Some(404))
        );
        assert!(matches!(diff.body, BodyDiff::Json { ref changes, .. } if changes.len() == 1));
        let unknown = compare(&store, "a.http#x", &ids[0], "nope").expect_err("unknown");
        assert_eq!(unknown.kind, "usage.unknown_body");
    }
}
