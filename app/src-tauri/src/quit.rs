//! Quitting and closing the window while tabs hold unsaved edits.
//!
//! The view reports whether anything is unsaved (`set_unsaved`). While it is, Quit and the window's
//! close button are held back and handed to the view as [`QUIT_REQUEST_EVENT`], which asks and then
//! calls `quit_app`. Without unsaved edits the app quits here, without waiting for the webview.
//!
//! Quit is a custom menu item: the predefined one calls `terminate:` on macOS, which `tao` only sees
//! as `applicationWillTerminate`, too late for `RunEvent::ExitRequested` to prevent it.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Runtime};

/// Kept in sync with `QUIT_REQUEST_EVENT` in `src/lib/ipc/client.ts`.
pub const QUIT_REQUEST_EVENT: &str = "quit-request";

/// Whether a tab has unsaved edits, as last reported by the view.
#[derive(Default)]
pub struct UnsavedEdits(AtomicBool);

impl UnsavedEdits {
    pub fn set(&self, unsaved: bool) {
        self.0.store(unsaved, Ordering::Relaxed);
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Quit asked for through the menu: asks the view while edits are unsaved, quits otherwise.
pub fn request_quit<R: Runtime>(app: &AppHandle<R>, unsaved: &UnsavedEdits) {
    if unsaved.get() {
        ask_view(app);
    } else {
        app.exit(0);
    }
}

/// Hands the decision to the view.
pub fn ask_view<R: Runtime>(app: &AppHandle<R>) {
    if let Err(error) = app.emit(QUIT_REQUEST_EVENT, ()) {
        eprintln!("relay: quit request not delivered: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_unsaved_until_the_view_reports_it() {
        let unsaved = UnsavedEdits::default();
        assert!(!unsaved.get());
        unsaved.set(true);
        assert!(unsaved.get());
        unsaved.set(false);
        assert!(!unsaved.get());
    }

    #[test]
    fn the_event_name_matches_the_frontend() {
        let client = include_str!("../../src/lib/ipc/client.ts");
        assert!(client.contains(&format!("QUIT_REQUEST_EVENT = '{QUIT_REQUEST_EVENT}'")));
    }
}
