// Release builds start without a console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod menu;

use tauri::{App, Emitter};

fn main() {
    tauri::Builder::default()
        .menu(menu::build)
        .on_menu_event(|app, event| {
            if let Err(error) = app.emit(menu::MENU_EVENT, event.id().as_ref()) {
                eprintln!("relay: menu event {:?} not delivered: {error}", event.id());
            }
        })
        .setup(register_special_menus)
        .run(tauri::generate_context!())
        .expect("relay failed to start");
}

/// macOS fills the Window menu with open windows and adds search to the Help menu, but only for
/// menus attached to the app, so this runs after the menu is set.
#[cfg(target_os = "macos")]
fn register_special_menus(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    if let Some(window) = menu
        .get(menu::WINDOW_MENU_ID)
        .and_then(|item| item.as_submenu().cloned())
    {
        window.set_as_windows_menu_for_nsapp()?;
    }
    if let Some(help) = menu
        .get(menu::HELP_MENU_ID)
        .and_then(|item| item.as_submenu().cloned())
    {
        help.set_as_help_menu_for_nsapp()?;
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)]
fn register_special_menus(_app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}
