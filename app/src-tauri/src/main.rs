// Release builds start without a console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod body_protocol;
mod body_store;
mod cli_install;
mod commands;
mod dto;
mod dto_spec;
mod dto_states;
mod dto_wave3;
mod example;
mod execution;
mod files;
mod i18n;
mod launch;
mod menu;
mod network;
mod quit;
mod run_command;
mod settings;
mod spec_state;
mod state;
mod updates;

use tauri::{Manager, WindowEvent};

fn main() {
    tauri::Builder::default()
        // No single-instance plugin: macOS hands a relay:// URL to the running app itself, and the
        // plugin's Linux dependencies are unmaintained (§13).
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(body_protocol::SCHEME, body_protocol::handle)
        // Managed before the menu is built, which reads it for File › Open Recent.
        .manage(menu::RecentFolders::default())
        .manage(quit::UnsavedEdits::default())
        .invoke_handler(tauri::generate_handler![
            commands::workspace::open_workspace,
            commands::workspace::pick_folder,
            commands::workspace::read_file,
            commands::workspace::save_file,
            commands::workspace::referenced_file,
            commands::workspace::outline,
            commands::workspace::external_change,
            commands::run::send,
            commands::run::run_paths,
            commands::run::cancel_run,
            commands::run::run_command,
            commands::run::export_junit,
            commands::history::history,
            commands::history::clear_history,
            commands::diff::diff_history,
            commands::workspace::create_file,
            commands::variables::explain_variable,
            commands::variables::list_variables,
            commands::variables::import_curl,
            commands::variable_overview::variable_overview,
            commands::variable_overview::reveal_variable,
            commands::variable_overview::clear_globals,
            commands::settings::trust_needs,
            commands::settings::set_trust,
            commands::settings::workspace_settings,
            commands::settings::save_workspace_settings,
            commands::variables::save_private_variable,
            commands::workspace::example_workspace,
            commands::history::save_body,
            commands::app::app_info,
            commands::app::app_settings,
            commands::app::save_app_settings,
            commands::app::network_settings,
            commands::app::save_network_settings,
            commands::app::set_recent_folders,
            commands::app::set_unsaved,
            commands::app::quit_app,
            commands::app::open_link,
            commands::updates::update_status,
            commands::updates::check_for_updates,
            launch::take_open_request,
            commands::terminal::cli_status,
            commands::terminal::install_cli,
            commands::terminal::uninstall_cli,
            commands::terminal::local_ijhttp,
            commands::spec_check::insert_schema_check,
            commands::spec::specs,
            commands::spec::match_requests,
            commands::spec::spec_coverage,
            commands::spec::choose_operation,
            commands::spec::operation_docs,
            commands::spec::add_remote_spec,
            commands::spec::reload_remote_spec,
            commands::spec::remove_remote_spec,
            commands::spec::ask_server,
            commands::form::request_form,
            commands::form::edit_request,
        ])
        .menu(menu::build)
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.state::<quit::UnsavedEdits>().get()
            {
                api.prevent_close();
                quit::ask_view(window.app_handle());
            }
        })
        .setup(|app| {
            app.manage(state::AppState::new(app.path().app_data_dir()?));
            launch::setup(app);
            if let Some(menu) = app.menu() {
                menu::register_special_menus(&menu)?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("relay failed to start");
}
