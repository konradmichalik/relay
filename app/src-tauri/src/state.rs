//! What the main window keeps between commands. Only the main window exists for now; a state per
//! window comes with multiple windows.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use relay_core::history::HistoryStore;
use relay_core::runner::{CancelToken, RunSession};
use relay_core::workspace::{ContentHash, Watcher};

use crate::body_store::BodyStore;
use crate::dto::LastRun;

pub struct AppState {
    data_dir: PathBuf,
    workspace: Mutex<Option<Arc<WorkspaceState>>>,
    pub bodies: Arc<Mutex<BodyStore>>,
    runs: Mutex<HashMap<String, CancelToken>>,
    next_run: AtomicU64,
}

/// Lives while the window shows one workspace. A run keeps its own `Arc`, so switching the
/// workspace mid-run does not mix sessions or histories.
pub struct WorkspaceState {
    pub root: PathBuf,
    pub history: HistoryStore,
    /// Globals, cookies and tokens shared by every Send and run in this window (owner decision).
    pub session: Mutex<RunSession>,
    pub last_run: Mutex<HashMap<PathBuf, LastRun>>,
    /// Dropping it stops watching.
    pub watcher: Mutex<Option<Watcher>>,
}

/// A poisoned lock only means another command panicked; the data is still usable.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// History folder of the workspace at `root`: a hash of the path, so names from the repository
/// never become folder names.
pub fn history_dir(data_dir: &Path, root: &Path) -> PathBuf {
    let hash = ContentHash::of(root.as_os_str().as_encoded_bytes()).to_hex();
    data_dir.join("history").join(&hash[..16])
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            workspace: Mutex::new(None),
            bodies: Arc::new(Mutex::new(BodyStore::default())),
            runs: Mutex::new(HashMap::new()),
            next_run: AtomicU64::new(1),
        }
    }

    pub fn workspace(&self) -> Option<Arc<WorkspaceState>> {
        lock(&self.workspace).clone()
    }

    /// The state for `root`: the current one when the root is unchanged, so globals and cookies
    /// survive reopening the same folder; a fresh session and history otherwise.
    pub fn switch_workspace(&self, root: &Path) -> Arc<WorkspaceState> {
        let mut current = lock(&self.workspace);
        if let Some(state) = current.as_ref().filter(|state| state.root == root) {
            return Arc::clone(state);
        }
        lock(&self.bodies).clear();
        let state = Arc::new(WorkspaceState {
            root: root.to_path_buf(),
            history: HistoryStore::new(history_dir(&self.data_dir, root)),
            session: Mutex::new(RunSession::default()),
            last_run: Mutex::new(HashMap::new()),
            watcher: Mutex::new(None),
        });
        *current = Some(Arc::clone(&state));
        state
    }

    pub fn register_run(&self, cancel: CancelToken) -> String {
        let id = format!("run-{}", self.next_run.fetch_add(1, Ordering::Relaxed));
        lock(&self.runs).insert(id.clone(), cancel);
        id
    }

    pub fn finish_run(&self, run_id: &str) {
        lock(&self.runs).remove(run_id);
    }

    /// `false` when the run already finished or never existed.
    pub fn cancel_run(&self, run_id: &str) -> bool {
        lock(&self.runs)
            .get(run_id)
            .inspect(|t| t.cancel())
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_the_same_root_keeps_the_session_and_another_root_replaces_it() {
        let state = AppState::new(PathBuf::from("/data"));
        let first = state.switch_workspace(Path::new("/a"));
        assert!(Arc::ptr_eq(
            &first,
            &state.switch_workspace(Path::new("/a"))
        ));
        let other = state.switch_workspace(Path::new("/b"));
        assert!(!Arc::ptr_eq(&first, &other));
    }

    #[test]
    fn history_folders_differ_per_root_and_hide_the_path() {
        let a = history_dir(Path::new("/data"), Path::new("/work/client-a"));
        let b = history_dir(Path::new("/data"), Path::new("/work/client-b"));
        assert_ne!(a, b);
        assert!(!a.display().to_string().contains("client-a"));
        assert_eq!(a.file_name().map(std::ffi::OsStr::len), Some(16));
    }

    #[test]
    fn cancel_reaches_a_registered_run_only() {
        let state = AppState::new(PathBuf::from("/data"));
        let token = CancelToken::default();
        let id = state.register_run(token.clone());
        assert!(state.cancel_run(&id));
        assert!(token.is_cancelled());
        state.finish_run(&id);
        assert!(!state.cancel_run(&id));
    }
}
