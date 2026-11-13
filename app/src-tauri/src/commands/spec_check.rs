//! Spec checks in the app (concept §7.4 "Enrich" and "Generate"): Send and runs compare each
//! response with the workspace's spec, and "Insert schema check as client.test" writes a
//! portable check into the request's response handler.
//!
//! [`spec_for_request`] picks the spec for a send: the one whose operation the request matched,
//! a remembered choice settling an ambiguous match. Otherwise, and for runs of several requests,
//! [`loaded_spec`] applies: the first spec the app state has loaded, or, while the first
//! background load after opening runs, a direct load.

use std::path::Path;
use std::sync::Arc;

use relay_core::runner::{RunOptions, Selector, select};
use relay_core::spec::{Spec, client_test_script, detect, insert_response_check};
use relay_core::syntax::parse_file;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::run::open_workspace;
use super::spec::targets;
use crate::dto::CommandError;
use crate::dto_spec::MatchResult;
use crate::dto_wave3::relative;
use crate::spec_state;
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

/// The first spec below `root` that loads, by the rules of the background load.
fn spec_below(root: &Path, trusted: bool) -> Option<Spec> {
    detect(root)
        .iter()
        .find_map(|file| spec_state::load_detected(file, root, trusted).ok())
}

/// The spec a send of the request at `index` (`RequestOutline.index`) of `text` is checked
/// against: the spec of the operation it matched (with the remembered choice), else
/// [`loaded_spec`]. A choice between operations of one spec is not carried into the check.
pub fn spec_for_request(
    workspace: &WorkspaceState,
    path: &Path,
    text: &str,
    index: usize,
    environment: Option<String>,
) -> Option<Arc<Spec>> {
    let matched = targets(workspace, path, text, environment)
        .ok()
        .and_then(|targets| {
            let target: Vec<_> = targets.into_iter().filter(|t| t.index == index).collect();
            let choices = lock(&workspace.config).operation_choices.clone();
            let file = relative(path, &workspace.root);
            let specs = lock(&workspace.specs);
            let found = spec_state::match_targets(&specs, &target, &file, &choices);
            match &found.first()?.result {
                MatchResult::Matched { operation, .. } => specs
                    .find(&operation.spec_id)?
                    .result
                    .as_ref()
                    .ok()
                    .cloned(),
                MatchResult::Ambiguous { .. } | MatchResult::NotInSpec { .. } => None,
            }
        });
    matched.or_else(|| loaded_spec(workspace))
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
    /// `SpecEndpoint.specId` of the matched operation; without it, the first ready spec that
    /// documents `method` and `operationPath`.
    #[serde(default)]
    pub spec_id: Option<String>,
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
    insert_in(&workspace, &request)
}

pub fn insert_in(
    workspace: &WorkspaceState,
    request: &SchemaCheckRequest,
) -> Result<SchemaCheckEdit, CommandError> {
    insert_check(spec_for_insert(workspace, request).as_deref(), request)
}

/// The spec named by `specId`, else the first ready one that documents the operation, else
/// [`loaded_spec`] (which reports an unknown operation).
fn spec_for_insert(workspace: &WorkspaceState, request: &SchemaCheckRequest) -> Option<Arc<Spec>> {
    let found = {
        let specs = lock(&workspace.specs);
        match &request.spec_id {
            Some(id) => specs
                .find(id)
                .and_then(|loaded| loaded.result.as_ref().ok().cloned()),
            None => specs
                .ready()
                .map(|(_, spec)| spec)
                .find(|spec| operation_index(spec, request).is_some())
                .cloned(),
        }
    };
    found.or_else(|| loaded_spec(workspace))
}

fn operation_index(spec: &Spec, request: &SchemaCheckRequest) -> Option<usize> {
    spec.operations.iter().position(|op| {
        op.method.eq_ignore_ascii_case(&request.method) && op.path == request.operation_path
    })
}

pub fn insert_check(
    spec: Option<&Spec>,
    request: &SchemaCheckRequest,
) -> Result<SchemaCheckEdit, CommandError> {
    let spec = spec.ok_or_else(|| CommandError::new("spec.none", "the workspace has no spec"))?;
    let operation = operation_index(spec, request).ok_or_else(|| {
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
    use relay_core::spec::{LoadOptions, load_file};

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
            spec_id: None,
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
