use tauri::State;

use crate::dto::{CommandError, History};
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
}
