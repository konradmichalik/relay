//! Response history per request: capped, bodies cut above a threshold, persisted, masked.

#[path = "runner_support/mod.rs"]
mod support;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use relay_core::engine::HttpEngine;
use relay_core::engine::Phase;
use relay_core::exchange::Redirect;
use relay_core::history::{HistoryStore, Record, Recorder, StoredError};
use relay_core::report::ScriptLocation;
use relay_core::report::{Check, CheckStatus};
use relay_core::runner::Runner;
use support::{start_echo, write};

fn record(url: &str, body: &[u8]) -> Record {
    Record {
        timestamp: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        environment: Some("local".to_owned()),
        method: "GET".to_owned(),
        url: url.to_owned(),
        status: Some(200),
        duration: Some(Duration::from_millis(12)),
        size_bytes: Some(body.len()),
        headers: vec![("content-type".to_owned(), "text/plain".to_owned())],
        body: body.to_vec(),
        checks: vec![Check {
            name: "ok".to_owned(),
            status: CheckStatus::Passed,
            message: None,
            line: Some(3),
        }],
        error: None,
        redirects: Vec::new(),
    }
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            found.extend(files_in(&path));
        } else {
            found.push(path.display().to_string());
        }
    }
    found
}

#[test]
fn entries_are_listed_newest_first_and_capped() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path()).with_limits(3, 1024);

    for n in 1..=5 {
        store
            .append("api.http#One", &record(&format!("http://h/{n}"), b"body"))
            .expect("append");
    }

    let listed = store.list("api.http#One").expect("list");
    let urls: Vec<_> = listed.iter().map(|l| l.entry.url.as_str()).collect();
    assert_eq!(urls, ["http://h/5", "http://h/4", "http://h/3"]);
    let positions: Vec<_> = listed.iter().map(|l| (l.position, l.total)).collect();
    assert_eq!(positions, [(1, 3), (2, 3), (3, 3)]);
    assert_eq!(
        files_in(temp.path()).len(),
        4,
        "three bodies and one index: {:?}",
        files_in(temp.path())
    );
}

#[test]
fn bodies_above_the_limit_are_cut_and_flagged() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path()).with_limits(50, 10);

    store
        .append(
            "k",
            &record("http://h/big", "aaaaaaaaaé and more".as_bytes()),
        )
        .expect("append");
    store
        .append("k", &record("http://h/small", b"tiny"))
        .expect("append");

    let small = store.get("k", 1).expect("get").expect("entry");
    let big = store.get("k", 2).expect("get").expect("entry");
    assert_eq!(small.body, b"tiny");
    assert!(!small.entry.body_truncated);
    assert_eq!(big.body, b"aaaaaaaaa", "cut before the split character");
    assert!(big.entry.body_truncated);
    assert_eq!(big.entry.size_bytes, Some(20));
}

#[test]
fn history_survives_a_new_store_on_the_same_folder() {
    let temp = tempfile::tempdir().expect("tempdir");
    let binary = [0u8, 159, 146, 150, 255];
    HistoryStore::new(temp.path())
        .append("api.http#One", &record("http://h/x", &binary))
        .expect("append");

    let reopened = HistoryStore::new(temp.path());
    let stored = reopened
        .get("api.http#One", 1)
        .expect("get")
        .expect("entry");

    assert_eq!(stored.body, binary);
    assert_eq!(stored.entry.url, "http://h/x");
    assert_eq!(stored.entry.environment.as_deref(), Some("local"));
    assert_eq!(stored.entry.status, Some(200));
    assert_eq!(stored.entry.duration_ms, Some(12));
    assert_eq!(stored.entry.timestamp_ms, 1_800_000_000_000);
    assert_eq!(stored.entry.checks[0].name, "ok");
    assert_eq!(stored.entry.headers[0].1, "text/plain");
    assert_eq!(reopened.get("api.http#One", 2).expect("get"), None);
    assert!(reopened.list("api.http#Other").expect("list").is_empty());
}

#[test]
fn clearing_a_key_leaves_other_keys() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path());
    store.append("a", &record("http://h/a", b"a")).expect("a");
    store.append("b", &record("http://h/b", b"b")).expect("b");

    store.clear("a").expect("clear");
    store.clear("never-seen").expect("clear unknown");

    assert!(store.list("a").expect("list a").is_empty());
    assert_eq!(store.list("b").expect("list b").len(), 1);
}

#[test]
fn clearing_everything_removes_every_key_and_the_store_still_appends() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path().join("history");
    let store = HistoryStore::new(&dir);
    store.clear_all().expect("clear before the first append");
    store.append("a", &record("http://h/a", b"a")).expect("a");
    store.append("b", &record("http://h/b", b"b")).expect("b");

    store.clear_all().expect("clear");

    assert!(store.list("a").expect("list a").is_empty());
    assert!(store.list("b").expect("list b").is_empty());
    assert!(!dir.exists());
    store
        .append("a", &record("http://h/a", b"a"))
        .expect("append again");
    assert_eq!(store.list("a").expect("list a").len(), 1);
}

#[test]
fn concurrent_appends_keep_every_entry() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(HistoryStore::new(temp.path()));

    let threads: Vec<_> = (0..8)
        .map(|t| {
            let store = Arc::clone(&store);
            std::thread::spawn(move || {
                for n in 0..5 {
                    let url = format!("http://h/{t}/{n}");
                    store
                        .append(&format!("k{t}"), &record(&url, b"x"))
                        .expect("own key");
                    store
                        .append("shared", &record(&url, b"x"))
                        .expect("shared key");
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().expect("join");
    }

    for t in 0..8 {
        assert_eq!(store.list(&format!("k{t}")).expect("list").len(), 5);
    }
    assert_eq!(store.list("shared").expect("list").len(), 40);
}

#[tokio::test]
async fn the_recorder_stores_what_the_report_shows() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let history = tempfile::tempdir().expect("history dir");
    let file = write(
        temp.path(),
        "api.http",
        "### One\nGET {{host}}/a?t={{token}}&__header=X-Echo:{{token}}\n\n> {%\nclient.test(\"ok\", () => client.assert(response.status === 200));\n%}\n\n### Broken\nGET {{host}}/{{missing}}\n",
    );
    let mut options = support::options(temp.path(), &host);
    options
        .cli_private_variables
        .insert("token".to_owned(), "SUPERSECRET".to_owned());
    let runner = Runner::new(HttpEngine::new().expect("engine"), options);
    let store = HistoryStore::new(history.path());
    let mut recorder = Recorder::new(&store, Some("local".to_owned()));
    let mut failures = Vec::new();

    let plan = runner.plan(&[file]).expect("plan");
    runner
        .execute_with(plan, &mut |event| {
            if let Err(error) = recorder.observe(&event) {
                failures.push(error.to_string());
            }
        })
        .await;

    assert!(failures.is_empty(), "{failures:?}");
    let stored = store.get("api.http#One", 1).expect("get").expect("entry");
    assert!(
        stored.entry.url.ends_with("/a?t=***&__header=X-Echo%3A***"),
        "{}",
        stored.entry.url
    );
    assert_eq!(stored.entry.environment.as_deref(), Some("local"));
    assert_eq!(stored.entry.checks[0].status, CheckStatus::Passed);
    assert!(
        stored
            .entry
            .headers
            .iter()
            .any(|(n, v)| n == "x-echo" && v == "***"),
        "{:?}",
        stored.entry.headers
    );
    for path in files_in(history.path()) {
        let bytes = std::fs::read(&path).expect("read");
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("SUPERSECRET"), "{path}: {text}");
    }
    assert!(
        store.list("api.http#Broken").expect("list").is_empty(),
        "a request that was never sent has no history"
    );
}

#[test]
fn bodies_are_found_by_entry_id_only_for_known_entries() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path());
    store
        .append("a.http#x", &record("http://h/1", b"first"))
        .expect("append");
    let id = store.list("a.http#x").expect("list")[0].entry.id.clone();

    assert_eq!(
        store.body("a.http#x", &id).expect("body"),
        Some(b"first".to_vec())
    );
    assert_eq!(store.body("a.http#x", "../index").expect("body"), None);
    assert_eq!(store.body("b.http#y", &id).expect("body"), None);
}

#[test]
fn redirects_error_phase_and_location_are_stored() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path());
    let redirect = Redirect {
        status: 302,
        url: "http://h/a".to_owned(),
        location: "http://h/b".to_owned(),
    };
    let error = StoredError {
        kind: "script.exception".to_owned(),
        message: "line 2: boom".to_owned(),
        phase: Some(Phase::Download),
        location: Some(ScriptLocation {
            file: "checks/fail.js".to_owned(),
            line: Some(2),
        }),
    };
    let stored = Record {
        redirects: vec![redirect.clone()],
        error: Some(error.clone()),
        ..record("http://h/b", b"x")
    };
    store.append("k", &stored).expect("append");

    let entry = &store.list("k").expect("list")[0].entry;
    let json = serde_json::to_value(entry).expect("json");

    assert_eq!(entry.redirects, [redirect]);
    assert_eq!(entry.error, Some(error));
    assert_eq!(
        json["redirects"],
        serde_json::json!([{"status": 302, "url": "http://h/a", "location": "http://h/b"}])
    );
    assert_eq!(json["error"]["phase"], "download");
    assert_eq!(
        json["error"]["location"],
        serde_json::json!({"file": "checks/fail.js", "line": 2})
    );
}

#[test]
fn entries_stored_before_redirects_and_error_details_still_load() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path());
    let failed = Record {
        error: Some(StoredError {
            kind: "transport.refused".to_owned(),
            message: "refused".to_owned(),
            phase: None,
            location: None,
        }),
        ..record("http://h/a", b"x")
    };
    store.append("k", &failed).expect("append");
    let index = files_in(temp.path())
        .into_iter()
        .find(|path| path.ends_with("index.json"))
        .expect("index");
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&index).expect("read")).expect("json");
    json["entries"][0]
        .as_object_mut()
        .expect("entry")
        .remove("redirects");
    std::fs::write(&index, serde_json::to_vec(&json).expect("bytes")).expect("write");

    let entry = &store.list("k").expect("list")[0].entry;
    let shown = serde_json::to_value(entry).expect("json");

    assert!(entry.redirects.is_empty());
    assert_eq!(shown["redirects"], serde_json::json!([]));
    assert_eq!(
        shown["error"],
        serde_json::json!({"kind": "transport.refused", "message": "refused"})
    );
}

#[cfg(unix)]
#[test]
fn history_files_are_readable_by_their_owner_only() {
    use std::os::unix::fs::PermissionsExt as _;

    let temp = tempfile::tempdir().expect("tempdir");
    let store = HistoryStore::new(temp.path());

    store
        .append("catalog.http#List", &record("http://h/a", b"{}"))
        .expect("append");

    let mut files = 0;
    for entry in walk(temp.path()) {
        let mode = std::fs::metadata(&entry)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "{}", entry.display());
        files += 1;
    }
    assert!(files >= 2, "a body and an index, got {files}");
}

#[cfg(unix)]
fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).expect("dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}
