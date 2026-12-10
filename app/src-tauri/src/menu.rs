//! Native menu (concept §6.3, §6.6).
//!
//! Custom items carry a command id (`file.openFolder`) whose label is the catalog key `menu.<id>`.
//! Selecting one emits [`MENU_EVENT`] with the id; the frontend registry in `src/lib/commands.ts`
//! dispatches it. Edit and Window items are predefined, so macOS handles them natively. Items
//! without an accelerator keep keys that must stay with the webview: `⎋`, `[` and `]` would stop
//! reaching the editor and the response panel if the menu owned them.
//!
//! The menu is rebuilt, not patched, when the interface language or the recent folders change.

use std::sync::Mutex;

use serde::Deserialize;
use tauri::menu::{
    AboutMetadata, Menu, MenuBuilder, MenuItem, MenuItemBuilder, Submenu, SubmenuBuilder,
};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::i18n::Catalog;
use crate::launch::OPEN_REQUEST_EVENT;
use crate::quit::{self, UnsavedEdits};
use crate::settings::{self, AppSettings};
use crate::state::lock;

pub const MENU_EVENT: &str = "menu";
pub const WINDOW_MENU_ID: &str = "window";
pub const HELP_MENU_ID: &str = "help";
const QUIT_MENU_ID: &str = "app.quit";
const RECENT_PREFIX: &str = "file.openRecent.";
const MAX_RECENT: usize = 10;

/// A folder of File › Open Recent, as the webview keeps it (`RecentFolder` in `contract.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RecentFolder {
    pub root: String,
    pub name: String,
}

/// The folders the webview last reported, newest first; item `file.openRecent.<n>` opens the n-th.
#[derive(Default)]
pub struct RecentFolders(Mutex<Vec<RecentFolder>>);

impl RecentFolders {
    pub fn set(&self, folders: Vec<RecentFolder>) {
        *lock(&self.0) = folders.into_iter().take(MAX_RECENT).collect();
    }

    fn list(&self) -> Vec<RecentFolder> {
        lock(&self.0).clone()
    }

    pub fn root_for(&self, id: &str) -> Option<String> {
        let index: usize = id.strip_prefix(RECENT_PREFIX)?.parse().ok()?;
        lock(&self.0).get(index).map(|folder| folder.root.clone())
    }
}

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let language = app
        .path()
        .app_data_dir()
        .map(|dir| settings::load::<AppSettings>(&settings::app_settings_path(&dir)).language)
        .unwrap_or_default();
    let catalog = Catalog::for_language(language);
    let recent = app
        .try_state::<RecentFolders>()
        .map(|folders| folders.list())
        .unwrap_or_default();
    MenuBuilder::new(app)
        .item(&app_menu(app, &catalog)?)
        .item(&file_menu(app, &catalog, &recent)?)
        .item(&edit_menu(app, &catalog)?)
        .item(&view_menu(app, &catalog)?)
        .item(&run_menu(app, &catalog)?)
        .item(&window_menu(app, &catalog)?)
        .item(&help_menu(app, &catalog)?)
        .build()
}

/// Replaces the menu after the language or the recent folders changed.
pub fn refresh<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let menu = build(app)?;
    app.set_menu(menu.clone())?;
    register_special_menus(&menu)
}

/// Quit is handled here (`quit.rs`) and recent folders open like `relay open <folder>`; every other
/// item goes to the webview.
pub fn handle_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if id == QUIT_MENU_ID {
        if let Some(unsaved) = app.try_state::<UnsavedEdits>() {
            quit::request_quit(app, &unsaved);
        }
        return;
    }
    let recent = app
        .try_state::<RecentFolders>()
        .and_then(|folders| folders.root_for(id));
    let delivered = match recent {
        Some(root) => app.emit(OPEN_REQUEST_EVENT, root),
        None => app.emit(MENU_EVENT, id),
    };
    if let Err(error) = delivered {
        eprintln!("relay: menu event {id:?} not delivered: {error}");
    }
}

fn command<R: Runtime>(
    app: &AppHandle<R>,
    catalog: &Catalog,
    id: &str,
    accelerator: Option<&str>,
) -> tauri::Result<MenuItem<R>> {
    let label = catalog.get(&format!("menu.{id}")).to_owned();
    let builder = MenuItemBuilder::with_id(id, label);
    match accelerator {
        Some(accelerator) => builder.accelerator(accelerator),
        None => builder,
    }
    .build(app)
}

fn app_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    let info = app.package_info();
    // The about panel is kept for platforms without a custom item; macOS shows Settings › About,
    // which also carries the conformance baseline and the trust commitments.
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..AboutMetadata::default()
    };
    // Only macOS has a Quit shortcut by convention; Windows and Linux quit through the close button.
    let quit_accelerator = cfg!(target_os = "macos").then_some("CmdOrCtrl+Q");
    let builder = SubmenuBuilder::new(app, &info.name);
    let builder = if cfg!(target_os = "macos") {
        builder.item(&command(app, catalog, "app.about", None)?)
    } else {
        builder.about_with_text(catalog.get("menu.app.about"), Some(about))
    };
    builder
        .separator()
        .item(&command(app, catalog, "app.settings", Some("CmdOrCtrl+,"))?)
        .separator()
        .services_with_text(catalog.get("menu.app.services"))
        .separator()
        .hide_with_text(catalog.get("menu.app.hide"))
        .hide_others_with_text(catalog.get("menu.app.hideOthers"))
        .show_all_with_text(catalog.get("menu.app.showAll"))
        .separator()
        .item(&command(app, catalog, QUIT_MENU_ID, quit_accelerator)?)
        .build()
}

fn file_menu<R: Runtime>(
    app: &AppHandle<R>,
    catalog: &Catalog,
    recent: &[RecentFolder],
) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, catalog.get("menu.file"))
        .item(&command(
            app,
            catalog,
            "file.openFolder",
            Some("CmdOrCtrl+O"),
        )?)
        .item(&recent_menu(app, catalog, recent)?)
        .separator()
        .item(&command(
            app,
            catalog,
            "file.import",
            Some("CmdOrCtrl+Shift+I"),
        )?)
        .item(&command(
            app,
            catalog,
            "file.newRequest",
            Some("CmdOrCtrl+N"),
        )?)
        .item(&command(app, catalog, "file.save", Some("CmdOrCtrl+S"))?)
        .separator()
        .item(&command(
            app,
            catalog,
            "file.closeTab",
            Some("CmdOrCtrl+W"),
        )?)
        .item(&command(
            app,
            catalog,
            "file.reopenClosedTab",
            Some("CmdOrCtrl+Shift+T"),
        )?)
        .build()
}

fn recent_menu<R: Runtime>(
    app: &AppHandle<R>,
    catalog: &Catalog,
    recent: &[RecentFolder],
) -> tauri::Result<Submenu<R>> {
    let mut builder = SubmenuBuilder::new(app, catalog.get("menu.file.openRecent"));
    for (index, folder) in recent.iter().enumerate() {
        builder = builder.item(
            &MenuItemBuilder::with_id(format!("{RECENT_PREFIX}{index}"), &folder.name)
                .build(app)?,
        );
    }
    let clear = MenuItemBuilder::with_id("file.clearRecent", catalog.get("menu.file.clearRecent"))
        .enabled(!recent.is_empty())
        .build(app)?;
    builder.separator().item(&clear).build()
}

fn edit_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, catalog.get("menu.edit"))
        .undo_with_text(catalog.get("menu.edit.undo"))
        .redo_with_text(catalog.get("menu.edit.redo"))
        .separator()
        .cut_with_text(catalog.get("menu.edit.cut"))
        .copy_with_text(catalog.get("menu.edit.copy"))
        .paste_with_text(catalog.get("menu.edit.paste"))
        .select_all_with_text(catalog.get("menu.edit.selectAll"))
        .separator()
        // ⌘F stays with the focused editor or response view (CodeMirror search).
        .item(&command(
            app,
            catalog,
            "edit.findInResponse",
            Some("CmdOrCtrl+Shift+F"),
        )?)
        .build()
}

fn view_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, catalog.get("menu.view"))
        .item(&command(
            app,
            catalog,
            "view.toggleSidebar",
            Some("CmdOrCtrl+B"),
        )?)
        .item(&command(
            app,
            catalog,
            "view.toggleResponse",
            Some("CmdOrCtrl+Alt+R"),
        )?)
        // Text/Form of the active tab; ⌘/ stays "toggle comment" in the editor (concept §6.3).
        .item(&command(
            app,
            catalog,
            "view.toggleForm",
            Some("CmdOrCtrl+Alt+F"),
        )?)
        .separator()
        .item(&command(app, catalog, "view.jumpTo", Some("CmdOrCtrl+K"))?)
        .item(&command(
            app,
            catalog,
            "view.allTabs",
            Some("CmdOrCtrl+Shift+A"),
        )?)
        .item(&command(
            app,
            catalog,
            "view.variables",
            Some("CmdOrCtrl+Shift+E"),
        )?)
        .separator()
        .item(&command(app, catalog, "view.historyPrevious", None)?)
        .item(&command(app, catalog, "view.historyNext", None)?)
        .separator()
        .fullscreen_with_text(catalog.get("menu.view.fullscreen"))
        .build()
}

fn run_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, catalog.get("menu.run"))
        .item(&command(app, catalog, "run.send", Some("CmdOrCtrl+Enter"))?)
        .item(&command(
            app,
            catalog,
            "run.testFile",
            Some("CmdOrCtrl+Shift+R"),
        )?)
        .item(&command(app, catalog, "run.cancel", Some("CmdOrCtrl+."))?)
        .separator()
        .item(&command(app, catalog, "run.runAgain", None)?)
        .item(&command(app, catalog, "run.rerunFailed", None)?)
        .item(&command(app, catalog, "run.exportJunit", None)?)
        .separator()
        .item(&command(app, catalog, "run.showLastRun", None)?)
        .item(&command(app, catalog, "run.backToResponse", None)?)
        .separator()
        .item(&command(
            app,
            catalog,
            "run.switchEnvironment",
            Some("CmdOrCtrl+E"),
        )?)
        .build()
}

fn window_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::with_id(app, WINDOW_MENU_ID, catalog.get("menu.window"))
        .minimize_with_text(catalog.get("menu.window.minimize"))
        .maximize_with_text(catalog.get("menu.window.zoom"))
        .build()
}

fn help_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::with_id(app, HELP_MENU_ID, catalog.get("menu.help"))
        .item(&command(app, catalog, "help.docs", None)?)
        .item(&command(app, catalog, "help.changelog", None)?)
        .item(&command(app, catalog, "help.issues", None)?)
        .build()
}

/// macOS fills the Window menu with open windows and adds search to the Help menu, but only for
/// menus attached to the app, so this runs after the menu is set.
#[cfg(target_os = "macos")]
pub fn register_special_menus<R: Runtime>(menu: &Menu<R>) -> tauri::Result<()> {
    if let Some(window) = menu
        .get(WINDOW_MENU_ID)
        .and_then(|item| item.as_submenu().cloned())
    {
        window.set_as_windows_menu_for_nsapp()?;
    }
    if let Some(help) = menu
        .get(HELP_MENU_ID)
        .and_then(|item| item.as_submenu().cloned())
    {
        help.set_as_help_menu_for_nsapp()?;
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)]
pub fn register_special_menus<R: Runtime>(_menu: &Menu<R>) -> tauri::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MENU_SOURCE: &str = include_str!("menu.rs");
    const COMMANDS_TS: &str = include_str!("../../src/lib/commands.ts");
    const EN: &str = include_str!("../../src/lib/i18n/en.json");

    fn frontend_command_ids() -> Vec<&'static str> {
        let list = COMMANDS_TS
            .split_once("COMMAND_IDS = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .expect("COMMAND_IDS array in commands.ts")
            .0;
        list.split('\'').skip(1).step_by(2).collect()
    }

    #[test]
    fn every_frontend_command_has_a_menu_item_and_a_label() {
        let ids = frontend_command_ids();
        assert!(!ids.is_empty());
        for id in ids {
            assert!(
                MENU_SOURCE.contains(&format!("\"{id}\"")),
                "{id} has no menu item"
            );
            assert!(EN.contains(&format!("\"menu.{id}\"")), "{id} has no label");
        }
    }

    fn folder(name: &str) -> RecentFolder {
        RecentFolder {
            root: format!("/work/{name}"),
            name: name.to_owned(),
        }
    }

    #[test]
    fn recent_items_resolve_to_their_folder_and_are_capped() {
        let recent = RecentFolders::default();
        recent.set((0..12).map(|n| folder(&format!("f{n}"))).collect());

        assert_eq!(recent.list().len(), MAX_RECENT);
        assert_eq!(
            recent.root_for("file.openRecent.1").as_deref(),
            Some("/work/f1")
        );
        assert_eq!(recent.root_for("file.openRecent.10"), None);
        assert_eq!(recent.root_for("file.openRecent.x"), None);
        assert_eq!(recent.root_for("file.openFolder"), None);
    }
}
