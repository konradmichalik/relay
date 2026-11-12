// Release builds start without a console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod body_protocol;
mod body_store;
mod cli_install;
mod commands;
mod dto;
mod dto_states;
mod dto_wave3;
mod example;
mod execution;
mod files;
mod i18n;
mod launch;
mod menu;
mod run_command;
mod settings;
mod state;

use tauri::{App, Emitter, Manager};

fn main() {
    tauri::Builder::default()
        // No single-instance plugin: macOS hands a relay:// URL to the running app itself, and the
        // plugin's Linux dependencies are unmaintained (§13).
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(body_protocol::SCHEME, body_protocol::handle)
        .invoke_handler(tauri::generate_handler![
            commands::workspace::open_workspace,
            commands::workspace::pick_folder,
            commands::workspace::read_file,
            commands::workspace::save_file,
            commands::workspace::outline,
            commands::workspace::external_change,
            commands::run::send,
            commands::run::run_paths,
            commands::run::cancel_run,
            commands::run::run_command,
            commands::run::export_junit,
            commands::history::history,
            commands::workspace::create_file,
            commands::variables::explain_variable,
            commands::variables::list_variables,
            commands::variables::import_curl,
            commands::settings::trust_needs,
            commands::settings::set_trust,
            commands::settings::workspace_settings,
            commands::settings::save_workspace_settings,
            commands::variables::save_private_variable,
            commands::workspace::example_workspace,
            commands::history::save_body,
            launch::take_open_request,
            commands::terminal::cli_status,
            commands::terminal::install_cli,
            commands::terminal::uninstall_cli,
            commands::terminal::local_ijhttp,
        ])
        .menu(menu::build)
        .on_menu_event(|app, event| {
            if let Err(error) = app.emit(menu::MENU_EVENT, event.id().as_ref()) {
                eprintln!("relay: menu event {:?} not delivered: {error}", event.id());
            }
        })
        .setup(|app| {
            app.manage(state::AppState::new(app.path().app_data_dir()?));
            launch::setup(app);
            register_special_menus(app)
        })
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
