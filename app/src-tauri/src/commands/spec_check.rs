//! Spec checks in the app (concept §7.4 "Enrich" and "Generate"): Send and runs compare each
//! response with the workspace's spec, and "Insert schema check as client.test" writes a
//! portable check into the request's response handler.
//!
//! [`loaded_spec`] is the one place that decides which spec applies: the first spec the app
//! state has loaded, or, while the first background load after opening runs, a direct load.

use std::path::Path;
use std::sync::Arc;

use relay_core::runner::{RunOptions, Selector, select};
use relay_core::spec::{
    LoadOptions, Spec, client_test_script, detect, insert_response_check, load_file,
};
use relay_core::syntax::parse_file;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::run::open_workspace;
use crate::dto::CommandError;
use crate::state::{AppState, WorkspaceState, lock};

/// The spec the workspace's responses are compared with, if it has one that loads.
pub fn loaded_spec(workspace: &WorkspaceState) -> Option<Arc<Spec>> {
    let (ready, indexing) = {
        let specs = lock(&workspace.specs);
        (specs.first_ready(), specs.indexing)
    };
    if ready.is_some() || !indexing {
        return ready;
    }
    let trusted = lock(&workspace.config).trusted;
    spec_below(&workspace.root, trusted).map(Arc::new)
}

/// The first spec below `root` that loads; symlinks out of an untrusted root are skipped.
fn spec_below(root: &Path, trusted: bool) -> Option<Spec> {
    let options = LoadOptions {
        allow_outside_workspace: trusted,
        ..LoadOptions::new(root)
    };
    detect(root)
        .into_iter()
        .filter(|file| trusted || !file.outside_root)
        .find_map(|file| load_file(&file.path, &options).ok())
}

/// `options` with the advisory schema check on; the app never runs strict, a deviation is a hint.
pub fn with_spec(options: RunOptions, spec: Option<Arc<Spec>>) -> RunOptions {
    RunOptions {
        spec,
        spec_strict: false,
        ..options
    }
}

/// Which request gets the check and what the response was matched to (from `result.schema`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaCheckRequest {
    pub path: String,
    /// The editor text, possibly unsaved.
    pub text: String,
    /// `RequestOutline.index`.
    pub index: usize,
    /// `matchedOperation.method` and `.path`.
    pub method: String,
    pub operation_path: String,
    pub status: u16,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SchemaCheckEdit {
    /// The whole text with the check inserted; the editor applies it as an edit.
    pub text: String,
}

/// "Insert schema check as client.test": the text with the check in the request's handler.
#[tauri::command]
pub async fn insert_schema_check(
    state: State<'_, AppState>,
    request: SchemaCheckRequest,
) -> Result<SchemaCheckEdit, CommandError> {
    let workspace = open_workspace(&state)?;
    insert_check(loaded_spec(&workspace).as_deref(), &request)
}

pub fn insert_check(
    spec: Option<&Spec>,
    request: &SchemaCheckRequest,
) -> Result<SchemaCheckEdit, CommandError> {
    let spec = spec.ok_or_else(|| CommandError::new("spec.none", "the workspace has no spec"))?;
    let operation = spec
        .operations
        .iter()
        .position(|op| {
            op.method.eq_ignore_ascii_case(&request.method) && op.path == request.operation_path
        })
        .ok_or_else(|| {
            CommandError::new(
                "spec.unknown_operation",
                format!(
                    "{} {} is not in the spec",
                    request.method, request.operation_path
                ),
            )
        })?;
    let script = client_test_script(spec, operation, request.status).ok_or_else(|| {
        CommandError::new(
            "spec.undocumented_status",
            format!(
                "status {} is not documented for this operation",
                request.status
            ),
        )
    })?;
    let parsed = parse_file(Path::new(&request.path), &request.text);
    let target = select(&parsed, &Selector::Key(request.index.to_string()))
        .map_err(|error| CommandError::new(error.kind, error.to_string()))?;
    let edit = insert_response_check(&parsed, target, &script)
        .map_err(|error| CommandError::new("spec.handler_file", error.to_string()))?;
    let text = format!(
        "{}{}{}",
        &request.text[..edit.offset],
        edit.insert,
        &request.text[edit.offset..]
    );
    Ok(SchemaCheckEdit { text })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookshelf() -> Spec {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec");
        load_file(
            &root.join("bookshelf/openapi.yaml"),
            &LoadOptions::new(&root),
        )
        .expect("spec")
    }

    fn request(text: &str, status: u16) -> SchemaCheckRequest {
        SchemaCheckRequest {
            path: "api.http".to_owned(),
            text: text.to_owned(),
            index: 2,
            method: "GET".to_owned(),
            operation_path: "/catalog/books/{bookId}".to_owned(),
            status,
        }
    }

    #[test]
    fn the_check_goes_into_the_selected_request() {
        let text = "GET http://h/health\n\n### Book\nGET http://h/catalog/books/b-1\n";
        let edit = insert_check(Some(&bookshelf()), &request(text, 200)).expect("edit");

        assert!(
            edit.text.starts_with("GET http://h/health\n\n### Book\nGET http://h/catalog/books/b-1\n\n> {%\n    client.test(\"GET /catalog/books/{bookId} returns 200 Book\""),
            "{}",
            edit.text
        );
        assert!(edit.text.ends_with("%}\n"), "{}", edit.text);
    }

    #[test]
    fn without_a_spec_or_a_documented_status_nothing_is_inserted() {
        let text = "GET http://h/health\n\n### Book\nGET http://h/catalog/books/b-1\n";
        let none = insert_check(None, &request(text, 200)).map_err(|e| e.kind);
        let undocumented =
            insert_check(Some(&bookshelf()), &request(text, 418)).map_err(|e| e.kind);

        assert_eq!(none, Err("spec.none".to_owned()));
        // `default` documents every other status of this operation.
        assert!(undocumented.is_ok());
    }

    #[test]
    fn the_first_spec_that_loads_is_used() {
        let dir = tempfile::tempdir().expect("dir");
        assert!(spec_below(dir.path(), false).is_none());
        std::fs::create_dir(dir.path().join("api")).expect("dir");
        std::fs::write(dir.path().join("api/a.openapi.yaml"), "openapi: [").expect("broken");
        std::fs::write(
            dir.path().join("openapi.yaml"),
            "openapi: 3.1.0\ninfo: {title: Shop, version: '1'}\npaths: {}\n",
        )
        .expect("spec");

        let spec = spec_below(dir.path(), false).expect("spec");
        assert_eq!(spec.title.as_deref(), Some("Shop"));
    }

    #[test]
    fn app_runs_stay_advisory() {
        let options = RunOptions {
            spec_strict: true,
            ..RunOptions::new(std::path::PathBuf::from("/w"))
        };
        let options = with_spec(options, Some(Arc::new(bookshelf())));
        assert!(options.spec.is_some() && !options.spec_strict);
    }
}
