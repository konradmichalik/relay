//! Debounced file watching (feature `watch`).
#![cfg(feature = "watch")]

use std::sync::mpsc;
use std::time::{Duration, Instant};

use relay_core::workspace::{WatchEvent, watch};

/// Generous, because `FSEvents` on macOS delivers with a latency of its own.
const FIRST_EVENT: Duration = Duration::from_secs(10);
/// Quiet time after which no further event is expected.
const SETTLE: Duration = Duration::from_millis(1500);

fn collect(rx: &mpsc::Receiver<WatchEvent>, expected: usize) -> Vec<WatchEvent> {
    let mut events = Vec::new();
    let deadline = Instant::now() + FIRST_EVENT;
    while events.len() < expected {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(event) => events.push(event),
            Err(_) => return events,
        }
    }
    while let Ok(event) = rx.recv_timeout(SETTLE) {
        events.push(event);
    }
    events
}

#[test]
fn reports_one_debounced_event_per_file_and_skips_ignored_paths() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::create_dir_all(root.join("node_modules/lib")).expect("mkdir");
    std::fs::create_dir_all(root.join("build")).expect("mkdir");
    std::fs::write(root.join(".gitignore"), "build/\n").expect("write");
    let (tx, rx) = mpsc::channel();

    let watcher = watch(&root, move |event| {
        let _ = tx.send(event);
    })
    .expect("watch");
    // Lets the platform watcher register before the first write.
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(root.join("node_modules/lib/x.http"), "GET http://a/\n").expect("write");
    std::fs::write(root.join("build/x.http"), "GET http://a/\n").expect("write");
    std::fs::write(root.join("notes.txt"), "x").expect("write");
    std::fs::write(root.join("http-client.env.json"), "{}").expect("write");
    std::fs::write(root.join("a.http"), "GET http://a/\n").expect("write");
    std::fs::write(root.join("a.http"), "GET http://b/\n").expect("write again");

    let mut events = collect(&rx, 2);
    drop(watcher);

    events.sort_by_key(|e| format!("{e:?}"));
    assert_eq!(
        events,
        [
            WatchEvent::Created(root.join("a.http")),
            WatchEvent::EnvChanged(root.join("http-client.env.json")),
        ]
    );
}

#[test]
fn reports_changes_and_removals() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::write(root.join("a.http"), "GET http://a/\n").expect("write");
    std::fs::write(root.join("b.http"), "GET http://a/\n").expect("write");
    let (tx, rx) = mpsc::channel();
    // FSEvents may still report the writes above; waiting lets them age out.
    std::thread::sleep(Duration::from_millis(500));

    let watcher = watch(&root, move |event| {
        let _ = tx.send(event);
    })
    .expect("watch");
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(root.join("a.http"), "GET http://changed/\n").expect("write");
    std::fs::remove_file(root.join("b.http")).expect("remove");

    let mut events = collect(&rx, 2);
    drop(watcher);

    events.sort_by_key(|e| format!("{e:?}"));
    assert_eq!(
        events,
        [
            WatchEvent::Changed(root.join("a.http")),
            WatchEvent::Removed(root.join("b.http")),
        ]
    );
}

#[test]
fn reports_spec_documents_but_not_other_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::create_dir_all(root.join("node_modules")).expect("mkdir");
    let (tx, rx) = mpsc::channel();

    let watcher = watch(&root, move |event| {
        let _ = tx.send(event);
    })
    .expect("watch");
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(root.join("node_modules/openapi.yaml"), "openapi: 3.1.0\n").expect("write");
    std::fs::write(root.join("notes.txt"), "x").expect("write");
    std::fs::write(root.join("openapi.yaml"), "openapi: 3.1.0\n").expect("write");
    std::fs::write(root.join("book.json"), "{}").expect("write");

    let mut events = collect(&rx, 2);
    drop(watcher);

    events.sort_by_key(|e| format!("{e:?}"));
    assert_eq!(
        events,
        [
            WatchEvent::DocumentChanged(root.join("book.json")),
            WatchEvent::DocumentChanged(root.join("openapi.yaml")),
        ]
    );
}
