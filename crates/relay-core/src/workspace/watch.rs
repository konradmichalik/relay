use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ignore::Match;
use ignore::gitignore::Gitignore;
use notify_debouncer_full::notify::event::{ModifyKind, RenameMode};
use notify_debouncer_full::notify::{self, EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{
    DebounceEventResult, DebouncedEvent, Debouncer, RecommendedCache, new_debouncer,
};

use super::discover::{is_env_file, scan};
use super::ignore_rules::{is_ignored_name, is_request_file};

/// Long enough to merge an editor's write-rename-chmod sequence, short
/// enough to feel immediate in the sidebar.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// A debounced change below the watched root. Paths are below the canonical root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    Created(PathBuf),
    Changed(PathBuf),
    Removed(PathBuf),
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    /// An env file was created, changed, removed or renamed.
    EnvChanged(PathBuf),
    /// Another `.json`, `.yaml` or `.yml` file was created, changed or removed. Spec files and
    /// the files their `$ref`s name are of this kind; the caller decides whether it cares.
    DocumentChanged(PathBuf),
    /// The platform dropped events or a folder appeared or vanished: scan again.
    Rescan,
}

#[derive(Debug)]
pub struct WatchError(pub notify::Error);

impl std::fmt::Display for WatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot watch the workspace: {}", self.0)
    }
}

impl std::error::Error for WatchError {}

/// Watching stops when this is dropped.
pub struct Watcher {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

/// Watches `root` recursively and calls `on_event` from a background thread
/// for every change that [`scan`] would see.
///
/// Platforms disagree on event kinds (`FSEvents` keeps a file's "created"
/// flag across later writes and reports a removal as a change), so whether a
/// request file was created, changed or removed is decided from the files
/// known since the initial scan and whether the path exists now.
pub fn watch(
    root: &Path,
    mut on_event: impl FnMut(WatchEvent) + Send + 'static,
) -> Result<Watcher, WatchError> {
    let initial = scan(root);
    let root = initial.root;
    let mut tracker = Tracker {
        known: initial.files.into_iter().map(|f| f.path).collect(),
        root: root.clone(),
    };
    let mut debouncer = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
        let Ok(events) = result else {
            on_event(WatchEvent::Rescan);
            return;
        };
        for event in tracker.batch(&events) {
            on_event(event);
        }
    })
    .map_err(WatchError)?;
    debouncer
        .watch(&root, RecursiveMode::Recursive)
        .map_err(WatchError)?;
    Ok(Watcher {
        _debouncer: debouncer,
    })
}

struct Tracker {
    root: PathBuf,
    /// Request files that exist as far as the caller has been told.
    known: HashSet<PathBuf>,
}

impl Tracker {
    /// One event per path and batch: the debouncer reports data and metadata changes apart.
    fn batch(&mut self, events: &[DebouncedEvent]) -> Vec<WatchEvent> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for event in events {
            if event.need_rescan() {
                push_new(&mut out, WatchEvent::Rescan);
                continue;
            }
            // Before `seen`: inotify reports the open of a written file first, and that must not
            // use up the path for the write that follows.
            if matches!(event.kind, EventKind::Access(_)) {
                continue;
            }
            if let EventKind::Modify(ModifyKind::Name(RenameMode::Both)) = event.kind
                && let [from, to] = event.paths.as_slice()
                && let Some(renamed) = self.rename(from, to)
            {
                seen.extend([from.clone(), to.clone()]);
                out.push(renamed);
                continue;
            }
            for path in &event.paths {
                if seen.insert(path.clone())
                    && let Some(mapped) = self.path_event(event.kind, path)
                {
                    push_new(&mut out, mapped);
                }
            }
        }
        out
    }

    fn rename(&mut self, from: &Path, to: &Path) -> Option<WatchEvent> {
        let tracked = self.known.contains(from) && !from.exists();
        let target = self.is_visible(to) && is_request_file(to) && to.is_file();
        if !(tracked && target) {
            return None;
        }
        self.known.remove(from);
        self.known.insert(to.to_path_buf());
        Some(WatchEvent::Renamed {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        })
    }

    fn path_event(&mut self, kind: EventKind, path: &Path) -> Option<WatchEvent> {
        if !self.is_visible(path) {
            return None;
        }
        if is_env_file(path) {
            return Some(WatchEvent::EnvChanged(path.to_path_buf()));
        }
        if is_request_file(path) {
            return self.request_event(path);
        }
        if is_document(path) && !path.is_dir() {
            return Some(WatchEvent::DocumentChanged(path.to_path_buf()));
        }
        // A folder's files are not listed in its event.
        let folder_like = path.is_dir() || (path.extension().is_none() && !path.exists());
        let structural = matches!(
            kind,
            EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
        );
        (folder_like && structural).then_some(WatchEvent::Rescan)
    }

    fn request_event(&mut self, path: &Path) -> Option<WatchEvent> {
        let path = path.to_path_buf();
        match (path.is_file(), self.known.contains(&path)) {
            (true, true) => Some(WatchEvent::Changed(path)),
            (true, false) => {
                self.known.insert(path.clone());
                Some(WatchEvent::Created(path))
            }
            (false, true) => {
                self.known.remove(&path);
                Some(WatchEvent::Removed(path))
            }
            // Created and removed again within one debounce window.
            (false, false) => None,
        }
    }

    /// Inside the root and not skipped by name or `.gitignore`. Env files
    /// count even when gitignored themselves, as in [`scan`].
    fn is_visible(&self, path: &Path) -> bool {
        if path == self.root
            || !path.starts_with(&self.root)
            || has_ignored_component(&self.root, path)
        {
            return false;
        }
        if is_env_file(path) {
            return path.parent().is_none_or(|dir| !is_gitignored(dir, true));
        }
        !is_gitignored(path, path.is_dir())
    }
}

/// The extensions spec detection looks at (`spec::detect`).
fn is_document(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["json", "yaml", "yml"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
        })
}

fn push_new(out: &mut Vec<WatchEvent>, event: WatchEvent) {
    if !out.contains(&event) {
        out.push(event);
    }
}

/// Whether any component of `path` below `root` is skipped by name.
fn has_ignored_component(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|rest| {
        rest.components()
            .any(|c| is_ignored_name(&c.as_os_str().to_string_lossy()))
    })
}

/// Whether a `.gitignore` in the folder of `path` or above ignores it. The
/// nearest file that matches decides, so a deeper `!pattern` wins, as in Git.
fn is_gitignored(path: &Path, is_dir: bool) -> bool {
    for dir in path.ancestors().skip(1) {
        let file = dir.join(".gitignore");
        if !file.is_file() {
            continue;
        }
        let (matcher, _) = Gitignore::new(&file);
        match matcher.matched_path_or_any_parents(path, is_dir) {
            Match::Ignore(_) => return true,
            Match::Whitelist(_) => return false,
            Match::None => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use notify_debouncer_full::notify::Event;
    use notify_debouncer_full::notify::event::{AccessKind, AccessMode, DataChange};

    use super::*;

    fn debounced(kind: EventKind, path: &Path) -> DebouncedEvent {
        DebouncedEvent::new(
            Event::new(kind).add_path(path.to_path_buf()),
            Instant::now(),
        )
    }

    #[test]
    fn a_write_is_a_change_even_when_the_platform_reports_the_open_first() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().canonicalize().expect("root");
        let file = root.join("a.http");
        std::fs::write(&file, "GET http://a/\n").expect("write");
        let mut tracker = Tracker {
            root,
            known: HashSet::from([file.clone()]),
        };
        // inotify reports the open, the write and the close apart, in that order.
        let events = [
            debounced(EventKind::Access(AccessKind::Open(AccessMode::Any)), &file),
            debounced(EventKind::Modify(ModifyKind::Data(DataChange::Any)), &file),
            debounced(
                EventKind::Access(AccessKind::Close(AccessMode::Write)),
                &file,
            ),
        ];

        assert_eq!(tracker.batch(&events), [WatchEvent::Changed(file)]);
    }
}
