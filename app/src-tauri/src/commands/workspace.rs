use std::path::{Path, PathBuf};
use std::sync::Arc;

use relay_core::paths::{PathError, trusted_path};
use relay_core::workspace::{ExternalChange, read_outline, scan, watch};
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::dto::{
    CommandError, FileOutline, HttpFile, LastRun, OpenedFile, ReferencedFile, SaveResult,
    Workspace, WorkspaceEvent,
};
use crate::files;
use crate::state::{AppState, WorkspaceState, lock};

/// Emitted to the main window for every watcher event; `WORKSPACE_EVENT` in `client.ts`.
pub const WORKSPACE_EVENT: &str = "workspace-event";
const MAIN_WINDOW: &str = "main";

/// Scans `root`, starts watching it and makes it the window's workspace. A different root
/// starts a fresh session (globals, cookies) and history; the same root keeps them.
#[tauri::command]
pub async fn open_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    root: String,
) -> Result<Workspace, CommandError> {
    let root = PathBuf::from(root);
    if !root.is_dir() {
        return Err(CommandError::new(
            "usage.not_a_folder",
            format!("{} is not a folder", root.display()),
        ));
    }
    let scanned = scan(&root);
    let workspace = state.switch_workspace(&scanned.root);
    start_watching(&app, &workspace);
    // The view calls this again after every file change; the specs load once per workspace and
    // then follow the watcher.
    if !lock(&workspace.specs).started {
        crate::commands::spec::reindex(&app, &workspace);
    }
    let last_run = lock(&workspace.last_run).clone();
    let files = scanned
        .files
        .iter()
        .map(|file| HttpFile {
            path: file.path.display().to_string(),
            relative: file.relative.display().to_string().replace('\\', "/"),
            read_only: file.read_only,
            outside_root: file.outside_root,
            request_count: read_outline(&file.path).map_or(0, |o| o.request_count),
            last_run: last_run.get(&file.path).copied().unwrap_or(LastRun::NotRun),
        })
        .collect();
    let opened = Workspace {
        name: scanned.root.file_name().map_or_else(
            || scanned.root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        ),
        root: scanned.root.display().to_string(),
        files,
        environments: files::environments(&scanned, &lock(&workspace.config).production_pattern()),
        env_files: files::env_files(&scanned),
        unprotected_private_env_files: files::display(&scanned.unprotected_private_env_files()),
    };
    crate::launch::trace("workspace-opened");
    Ok(opened)
}

/// Builds the watcher on a thread of its own: it walks every folder below the root, `vendor` and
/// `node_modules` included, which takes seconds in a large project and must not hold up opening
/// it. A rescan follows, so what changed while it was being built shows up.
fn start_watching(app: &AppHandle, workspace: &Arc<WorkspaceState>) {
    if !workspace.claim_watcher() {
        return;
    }
    let app = app.clone();
    let workspace = Arc::clone(workspace);
    std::thread::spawn(move || {
        let emitter = app.clone();
        let root = workspace.root.clone();
        let emit = move |event| {
            if let relay_core::workspace::WatchEvent::DocumentChanged(path) = &event {
                crate::commands::spec::document_changed(
                    &emitter,
                    &emitter.state::<AppState>(),
                    &root,
                    path,
                );
            }
            let Some(event) = WorkspaceEvent::from_watch(event) else {
                return;
            };
            if let Err(error) = emitter.emit_to(MAIN_WINDOW, WORKSPACE_EVENT, event) {
                eprintln!("relay: workspace event not delivered: {error}");
            }
        };
        match watch(&workspace.root, emit) {
            Ok(started) => {
                *lock(&workspace.watcher) = Some(started);
                // Only for the workspace the window still shows: what changed while the watcher was
                // being built is read again (files by the view, specs here, buffers by the view).
                let shown = app
                    .state::<AppState>()
                    .workspace()
                    .is_some_and(|current| Arc::ptr_eq(&current, &workspace));
                if shown {
                    crate::commands::spec::reindex(&app, &workspace);
                    if let Err(error) =
                        app.emit_to(MAIN_WINDOW, WORKSPACE_EVENT, WorkspaceEvent::Rescan)
                    {
                        eprintln!("relay: workspace event not delivered: {error}");
                    }
                }
            }
            Err(error) => {
                eprintln!("relay: {error}");
                // The view opens the root again after changes: that tries once more.
                workspace.release_watcher();
            }
        }
    });
}

/// The native folder picker; `None` when cancelled.
#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, CommandError> {
    // Blocking is fine: async commands run off the main thread, which shows the dialog.
    let picked = app.dialog().file().blocking_pick_folder();
    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| path.display().to_string()))
}

#[tauri::command]
pub async fn read_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<OpenedFile, CommandError> {
    let path = inside_workspace(&state, &path)?;
    files::read(&path).map_err(|error| CommandError::io(&path, &error))
}

#[tauri::command]
pub async fn save_file(
    state: State<'_, AppState>,
    path: String,
    text: String,
    base_hash: String,
) -> Result<SaveResult, CommandError> {
    let path = inside_workspace(&state, &path)?;
    files::save(&path, &text, &base_hash).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", path.display()),
        )
    })
}

/// The text of the file `reference` names in the `.http` file `path` (handler or body file), so
/// the view can show what a send would run or send. Reads what a send may read, nothing else:
/// see [`files::referenced`].
#[tauri::command]
pub async fn referenced_file(
    state: State<'_, AppState>,
    path: String,
    reference: String,
) -> Result<ReferencedFile, CommandError> {
    let http_file = inside_workspace(&state, &path)?;
    let trusted = state
        .workspace()
        .is_some_and(|workspace| lock(&workspace.config).trusted);
    files::referenced(&http_file, &reference, trusted)
}

/// Outline and diagnostics of unsaved `text` as the content of `path`.
#[tauri::command]
pub async fn outline(path: String, text: String) -> FileOutline {
    relay_core::workspace::outline(Path::new(&path), &text).into()
}

#[tauri::command]
pub async fn external_change(
    state: State<'_, AppState>,
    base_hash: String,
    dirty: bool,
    path: String,
) -> Result<ExternalChange, CommandError> {
    let path = inside_workspace(&state, &path)?;
    files::external_change(&base_hash, dirty, &path)
        .map_err(|error| CommandError::io(&path, &error))
}

/// Creates an empty request file at `relative_path` below the open folder. The watcher reports
/// it as `created` like any other new file.
#[tauri::command]
pub async fn create_file(
    state: State<'_, AppState>,
    relative_path: String,
) -> Result<HttpFile, CommandError> {
    let workspace = state
        .workspace()
        .ok_or_else(|| CommandError::new("usage.no_workspace", "no folder is open"))?;
    let path = files::create(&workspace.root, &relative_path)?;
    Ok(HttpFile {
        relative: crate::dto_wave3::relative(&path, &workspace.root),
        path: path.display().to_string(),
        read_only: false,
        outside_root: false,
        request_count: 0,
        last_run: LastRun::NotRun,
    })
}

/// Copies the bundled example workspace into the app data folder (once; later calls keep the
/// user's edits) and returns its absolute path for `openWorkspace`.
#[tauri::command]
pub async fn example_workspace(app: AppHandle) -> Result<String, CommandError> {
    let unavailable = |error: tauri::Error| {
        CommandError::new(
            "usage.example_unavailable",
            format!("no example workspace: {error}"),
        )
    };
    let bundled = app
        .path()
        .resolve(crate::example::FOLDER, BaseDirectory::Resource)
        .map_err(unavailable)?;
    let data = app.path().app_data_dir().map_err(unavailable)?;
    crate::example::ensure(&bundled, &data)
        .map(|path| path.display().to_string())
        .map_err(|error| {
            CommandError::new(
                "usage.unwritable_file",
                format!("cannot copy the example workspace: {error}"),
            )
        })
}

/// File commands only reach files of the open folder, symlinks resolved: the webview must not
/// be able to read or overwrite arbitrary files (concept §12.1).
pub fn inside_workspace(state: &AppState, path: &str) -> Result<PathBuf, CommandError> {
    let workspace = state
        .workspace()
        .ok_or_else(|| CommandError::new("usage.no_workspace", "no folder is open"))?;
    trusted_path(Path::new(path), &workspace.root, false).map_err(|error| match error {
        PathError::Missing(error) => CommandError::io(Path::new(path), &error),
        PathError::OutsideWorkspace => CommandError::new(
            "resolve.path_outside_workspace",
            format!("{path} is outside the open folder"),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_commands_reach_only_files_inside_the_open_folder() {
        let data = tempfile::tempdir().expect("data");
        let root = tempfile::tempdir().expect("root");
        let outside = tempfile::tempdir().expect("outside");
        let root_path = root.path().canonicalize().expect("canonical");
        std::fs::write(root_path.join("api.http"), "GET http://x\n").expect("inside");
        std::fs::write(outside.path().join("secret.txt"), "x").expect("outside");
        std::os::unix::fs::symlink(
            outside.path().join("secret.txt"),
            root_path.join("link.http"),
        )
        .expect("symlink");
        let state = AppState::new(data.path().to_path_buf());
        let path = |p: &Path| p.display().to_string();

        let before = inside_workspace(&state, &path(&root_path.join("api.http")));
        state.switch_workspace(&root_path);
        let inside = inside_workspace(&state, &path(&root_path.join("api.http")));
        let escaped = inside_workspace(&state, &path(&outside.path().join("secret.txt")));
        let linked = inside_workspace(&state, &path(&root_path.join("link.http")));

        assert_eq!(before.expect_err("no workspace").kind, "usage.no_workspace");
        assert_eq!(inside.expect("inside"), root_path.join("api.http"));
        for result in [escaped, linked] {
            assert_eq!(
                result.expect_err("outside").kind,
                "resolve.path_outside_workspace"
            );
        }
    }
}
