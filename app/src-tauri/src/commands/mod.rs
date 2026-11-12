//! Tauri commands, one module per topic. Names, arguments, results and errors are documented in
//! `docs/ipc.md`; the TypeScript side is `app/src/lib/ipc/client.ts`.

pub mod app;
pub mod history;
pub mod run;
pub mod settings;
pub mod terminal;
pub mod updates;
pub mod variables;
pub mod workspace;
