//! Native menu skeleton (concept §6.3, §6.6).
//!
//! Custom items carry a command id (`file.openFolder`) whose label is the catalog key `menu.<id>`.
//! Selecting one emits [`MENU_EVENT`] with the id; the frontend registry in `src/lib/commands.ts`
//! dispatches it. Edit and Window items are predefined, so macOS handles them natively.

use tauri::menu::{
    AboutMetadata, Menu, MenuBuilder, MenuItem, MenuItemBuilder, Submenu, SubmenuBuilder,
};
use tauri::{AppHandle, Runtime};

use crate::i18n::Catalog;

pub const MENU_EVENT: &str = "menu";
pub const WINDOW_MENU_ID: &str = "window";
pub const HELP_MENU_ID: &str = "help";

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let catalog = Catalog::from_system();
    MenuBuilder::new(app)
        .item(&app_menu(app, &catalog)?)
        .item(&file_menu(app, &catalog)?)
        .item(&edit_menu(app, &catalog)?)
        .item(&view_menu(app, &catalog)?)
        .item(&run_menu(app, &catalog)?)
        .item(&window_menu(app, &catalog)?)
        .item(&help_menu(app, &catalog)?)
        .build()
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
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..AboutMetadata::default()
    };
    SubmenuBuilder::new(app, &info.name)
        .about_with_text(catalog.get("menu.app.about"), Some(about))
        .separator()
        .item(&command(app, catalog, "app.settings", Some("CmdOrCtrl+,"))?)
        .separator()
        .services_with_text(catalog.get("menu.app.services"))
        .separator()
        .hide_with_text(catalog.get("menu.app.hide"))
        .hide_others_with_text(catalog.get("menu.app.hideOthers"))
        .show_all_with_text(catalog.get("menu.app.showAll"))
        .separator()
        .quit_with_text(catalog.get("menu.app.quit"))
        .build()
}

fn file_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, catalog.get("menu.file"))
        .item(&command(
            app,
            catalog,
            "file.openFolder",
            Some("CmdOrCtrl+O"),
        )?)
        .item(&command(
            app,
            catalog,
            "file.import",
            Some("CmdOrCtrl+Shift+I"),
        )?)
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

fn edit_menu<R: Runtime>(app: &AppHandle<R>, catalog: &Catalog) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, catalog.get("menu.edit"))
        .undo_with_text(catalog.get("menu.edit.undo"))
        .redo_with_text(catalog.get("menu.edit.redo"))
        .separator()
        .cut_with_text(catalog.get("menu.edit.cut"))
        .copy_with_text(catalog.get("menu.edit.copy"))
        .paste_with_text(catalog.get("menu.edit.paste"))
        .select_all_with_text(catalog.get("menu.edit.selectAll"))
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
        .separator()
        .item(&command(app, catalog, "view.jumpTo", Some("CmdOrCtrl+K"))?)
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
        .build()
}

#[cfg(test)]
mod tests {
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
}
