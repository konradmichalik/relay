//! Tauri commands, one module per topic. Names, arguments, results and errors are documented in
//! `docs/ipc.md`; the TypeScript side is `app/src/lib/ipc/client.ts`.

pub mod app;
pub mod diff;
pub mod form;
pub mod history;
pub mod run;
pub mod settings;
pub mod spec;
pub mod spec_check;
pub mod terminal;
pub mod updates;
pub mod variable_overview;
pub mod variables;
pub mod workspace;
