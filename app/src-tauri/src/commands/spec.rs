//! API specs of the open workspace (M5, concept §7): overview, matching requests to operations,
//! operation docs and remote specs. The logic lives in `crate::spec_state`; remote fetches happen
//! only in the commands the user triggers (add, reload, ask the server).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use relay_core::engine::{Engine, HttpEngine};
use relay_core::paths::replace_file;
use relay_core::runner::{CancelToken, RequestTarget, request_targets};
use relay_core::spec::{coverage_requests, load_bytes};
use relay_core::syntax::parse_file;
use relay_core::workspace::scan;
use relay_core::{RequestOptions, ResolvedRequest};
use tauri::{AppHandle, Emitter, State};

use super::app::network_settings_in;
use super::run::{open_workspace, run_options};
use super::updates::now_ms;
use super::workspace::inside_workspace;
use crate::dto::CommandError;
use crate::dto_spec::{
    AskServerQuery, AskServerResult, OperationChoice, OperationDocs, OperationRef,
    RequestSpecMatch, SpecCoverage, SpecCoverageQuery, SpecEvent, SpecMatchQuery, SpecOverview,
    SpecSource, SpecSummary,
};
use crate::dto_wave3::relative;
use crate::network::NetworkSettings;
use crate::settings::{RemoteSpec, WorkspaceConfig};
use crate::spec_state::{self, LoadedSpec};
use crate::state::{AppState, WorkspaceState, lock};

/// Emitted when the specs were read again; `SPEC_EVENT` in `client.ts`.
pub const SPEC_EVENT: &str = "spec-event";
const MAIN_WINDOW: &str = "main";

/// The paths "Ask the server" tries, in this order (concept §7.2).
pub const PROBE_PATHS: [&str; 4] = [
    "/openapi.json",
    "/v3/api-docs",
    "/swagger.json",
    "/api-docs",
];
const PHASE_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(20);
/// Larger than any real spec; a server that streams more is not answering with one.
const MAX_SPEC_BYTES: usize = 20 * 1024 * 1024;

/// Reads the specs again off the UI thread and tells the view when done.
pub fn reindex(app: &AppHandle, workspace: &Arc<WorkspaceState>) {
    let app = app.clone();
    spec_state::reindex(workspace, move || {
        if let Err(error) = app.emit_to(MAIN_WINDOW, SPEC_EVENT, SpecEvent::SpecsChanged) {
            eprintln!("relay: spec event not delivered: {error}");
        }
    });
}

/// A watcher event for a `.json`/`.yaml` file: re-read the specs when it is one of theirs.
pub fn document_changed(app: &AppHandle, state: &AppState, root: &Path, path: &Path) {
    let Some(workspace) = state.workspace().filter(|w| w.root == root) else {
        return;
    };
    if spec_state::concerns(&lock(&workspace.specs), path) {
        reindex(app, &workspace);
    }
}

#[tauri::command]
pub async fn specs(state: State<'_, AppState>) -> Result<SpecOverview, CommandError> {
    let workspace = open_workspace(&state)?;
    let overview = lock(&workspace.specs).overview(&workspace.root);
    Ok(overview)
}

#[tauri::command]
pub async fn match_requests(
    state: State<'_, AppState>,
    query: SpecMatchQuery,
) -> Result<Vec<RequestSpecMatch>, CommandError> {
    match_in(&state, &query)
}

pub fn match_in(
    state: &AppState,
    query: &SpecMatchQuery,
) -> Result<Vec<RequestSpecMatch>, CommandError> {
    let workspace = open_workspace(state)?;
    let path = inside_workspace(state, &query.path)?;
    if lock(&workspace.specs).ready().next().is_none() {
        return Ok(Vec::new());
    }
    let targets = targets(&workspace, &path, &query.text, query.environment.clone())?;
    let choices = lock(&workspace.config).operation_choices.clone();
    let file = relative(&path, &workspace.root);
    Ok(spec_state::match_targets(
        &lock(&workspace.specs),
        &targets,
        &file,
        &choices,
    ))
}

/// Request URLs resolved like a send of `text`, nothing sent. Globals are left out while a run
/// holds the session, as for the variable hover.
pub fn targets(
    workspace: &WorkspaceState,
    path: &Path,
    text: &str,
    environment: Option<String>,
) -> Result<Vec<RequestTarget>, CommandError> {
    let options = run_options(workspace, environment, &CancelToken::default());
    let globals = workspace
        .session
        .try_lock()
        .map(|session| session.globals().clone())
        .unwrap_or_default();
    request_targets(&options, &globals, path, text)
        .map_err(|error| CommandError::new(error.kind(), error.to_string()))
}

#[tauri::command]
pub async fn spec_coverage(
    state: State<'_, AppState>,
    query: SpecCoverageQuery,
) -> Result<SpecCoverage, CommandError> {
    coverage_in(&state, &query)
}

/// Every `.http` file of the workspace as saved, resolved with the environment, env files,
/// trust and the window's globals like `matchRequests`, matched against every ready spec.
pub fn coverage_in(
    state: &AppState,
    query: &SpecCoverageQuery,
) -> Result<SpecCoverage, CommandError> {
    let workspace = open_workspace(state)?;
    if lock(&workspace.specs).ready().next().is_none() {
        return Ok(lock(&workspace.specs).coverage(&[]));
    }
    let options = run_options(
        &workspace,
        query.environment.clone(),
        &CancelToken::default(),
    );
    let without_environment = run_options(&workspace, None, &CancelToken::default());
    let globals = workspace
        .session
        .try_lock()
        .map(|session| session.globals().clone())
        .unwrap_or_default();
    let mut requests = Vec::new();
    for file in scan(&workspace.root).files {
        // A file whose env files lack the environment, or are broken, still counts with its
        // written URLs (`template_url`); an unreadable file has no requests to count.
        let Ok(text) = std::fs::read_to_string(&file.path) else {
            continue;
        };
        let Ok(mut ctx) = options
            .context(&file.path)
            .or_else(|_| without_environment.context(&file.path))
        else {
            continue;
        };
        ctx.globals.clone_from(&globals);
        let display = relative(&file.path, &workspace.root);
        requests.extend(coverage_requests(
            &parse_file(&file.path, &text),
            &display,
            &ctx,
        ));
    }
    Ok(lock(&workspace.specs).coverage(&requests))
}

#[tauri::command]
pub async fn choose_operation(
    state: State<'_, AppState>,
    choice: OperationChoice,
) -> Result<(), CommandError> {
    choose_in(&state, choice)
}

pub fn choose_in(state: &AppState, choice: OperationChoice) -> Result<(), CommandError> {
    let workspace = open_workspace(state)?;
    let path = inside_workspace(state, &choice.path)?;
    let key = format!("{}#{}", relative(&path, &workspace.root), choice.key);
    store(&workspace, |config| {
        let mut choices = config.operation_choices;
        match choice.operation {
            Some(operation) => choices.insert(key, operation),
            None => choices.remove(&key),
        };
        WorkspaceConfig {
            operation_choices: choices,
            ..config
        }
    })
}

#[tauri::command]
pub async fn operation_docs(
    state: State<'_, AppState>,
    operation: OperationRef,
) -> Result<Option<OperationDocs>, CommandError> {
    let workspace = open_workspace(&state)?;
    let docs = spec_state::docs(&lock(&workspace.specs), &operation, &workspace.root);
    Ok(docs)
}

#[tauri::command]
pub async fn add_remote_spec(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<SpecSummary, CommandError> {
    let workspace = open_workspace(&state)?;
    let url = checked_url(&url)?;
    let options = fetch_options(&network_settings_in(state.data_dir()))?;
    let bytes = fetch(&app, &url, &options).await?;
    let summary = store_remote(&workspace, &url, &bytes, now_ms())?;
    reindex(&app, &workspace);
    Ok(summary)
}

/// The same as adding; a failed fetch leaves the cached copy and its date untouched.
#[tauri::command]
pub async fn reload_remote_spec(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<SpecSummary, CommandError> {
    add_remote_spec(app, state, url).await
}

#[tauri::command]
pub async fn remove_remote_spec(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<(), CommandError> {
    let workspace = open_workspace(&state)?;
    remove_remote(&workspace, &url)?;
    reindex(&app, &workspace);
    Ok(())
}

pub fn remove_remote(workspace: &WorkspaceState, url: &str) -> Result<(), CommandError> {
    store(workspace, |config| WorkspaceConfig {
        remote_specs: config
            .remote_specs
            .into_iter()
            .filter(|remote| remote.url != url)
            .collect(),
        ..config
    })?;
    // A cache file that is already gone is what removing wants.
    let _ = std::fs::remove_file(spec_state::cache_file(&workspace.spec_cache, url));
    Ok(())
}

/// Tries the common spec paths on the host of the active file's first absolute request URL.
#[tauri::command]
pub async fn ask_server(
    app: AppHandle,
    state: State<'_, AppState>,
    query: AskServerQuery,
) -> Result<AskServerResult, CommandError> {
    let workspace = open_workspace(&state)?;
    let no_host = || {
        CommandError::new(
            "spec.no_host",
            "no request of the active file has an absolute http or https URL in this environment",
        )
    };
    let (Some(path), Some(text)) = (&query.path, &query.text) else {
        return Err(no_host());
    };
    let path = inside_workspace(&state, path)?;
    let targets = targets(&workspace, &path, text, query.environment.clone())?;
    let origin = targets
        .iter()
        .find_map(|target| origin_of(&target.url))
        .ok_or_else(no_host)?;
    let options = fetch_options(&network_settings_in(state.data_dir()))?;
    let mut tried = Vec::new();
    for probe in PROBE_PATHS {
        let url = format!("{origin}{probe}");
        tried.push(url.clone());
        let Ok(bytes) = fetch(&app, &url, &options).await else {
            continue;
        };
        if load_bytes(&bytes, &url).is_err() {
            continue;
        }
        let spec = store_remote(&workspace, &url, &bytes, now_ms())?;
        reindex(&app, &workspace);
        return Ok(AskServerResult {
            origin,
            tried,
            found: Some(url),
            spec: Some(spec),
        });
    }
    Ok(AskServerResult {
        origin,
        tried,
        found: None,
        spec: None,
    })
}

/// `scheme://host[:port]` of a resolved URL, without user name and password. A URL without scheme gets `http://`, as a send does;
/// one that starts with a path or still holds a variable in its host has no origin.
pub fn origin_of(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let (scheme, rest) = if lower.starts_with("https://") {
        ("https", &url[8..])
    } else if lower.starts_with("http://") {
        ("http", &url[7..])
    } else if url.starts_with('/') || url.contains("://") {
        return None;
    } else {
        ("http", url)
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // User name and password never reach the settings, labels or messages.
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let usable = !host.is_empty() && !host.contains("{{") && !host.contains(char::is_whitespace);
    usable.then(|| format!("{scheme}://{host}"))
}

/// An http or https URL to fetch a spec from. A URL with user name or password is refused,
/// since the URL is stored in the workspace settings and shown as the spec's name.
pub fn checked_url(url: &str) -> Result<String, CommandError> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    let authority = rest.map(|rest| rest.split(['/', '?', '#']).next().unwrap_or(""));
    if authority.is_some_and(|authority| authority.contains('@')) {
        return Err(CommandError::new(
            "spec.invalid_url",
            "a spec URL cannot hold a user name or password",
        ));
    }
    let has_host = |rest: &str| !rest.is_empty() && !rest.starts_with('/');
    let ok = rest.is_some_and(has_host);
    if ok && !url.contains(char::is_whitespace) {
        Ok(url.to_owned())
    } else {
        Err(CommandError::new(
            "spec.invalid_url",
            format!("{url} is not an http or https URL"),
        ))
    }
}

/// Validates `bytes` as a spec, writes the cached copy and records the URL with its date.
pub fn store_remote(
    workspace: &WorkspaceState,
    url: &str,
    bytes: &[u8],
    now: u64,
) -> Result<SpecSummary, CommandError> {
    let spec = load_bytes(bytes, url).map_err(|error| {
        let problem = spec_state::problem(&error, &workspace.root);
        CommandError::new(problem.code, problem.message)
    })?;
    let unwritable = |error: std::io::Error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", workspace.spec_cache.display()),
        )
    };
    std::fs::create_dir_all(&workspace.spec_cache).map_err(unwritable)?;
    let file = spec_state::cache_file(&workspace.spec_cache, url);
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    replace_file(&workspace.spec_cache, &name, bytes).map_err(unwritable)?;
    let remote = RemoteSpec {
        url: url.to_owned(),
        loaded_at: Some(now),
    };
    store(workspace, |config| {
        let mut remotes = config.remote_specs;
        match remotes.iter_mut().find(|r| r.url == remote.url) {
            Some(existing) => *existing = remote.clone(),
            None => remotes.push(remote.clone()),
        }
        WorkspaceConfig {
            remote_specs: remotes,
            ..config
        }
    })?;
    let loaded = LoadedSpec {
        id: url.to_owned(),
        source: SpecSource::Remote {
            url: url.to_owned(),
            loaded_at: Some(now),
        },
        result: Ok(Arc::new(spec)),
    };
    Ok(spec_state::summary(&loaded, &workspace.root))
}

/// Settings › Network (proxy, redirect limit) for a spec download, with timeouts no longer than
/// the short ones of a download, no cookie jar, and the spec cap enforced while reading.
pub fn fetch_options(network: &NetworkSettings) -> Result<RequestOptions, CommandError> {
    let defaults = network
        .request_defaults()
        .map_err(|message| CommandError::new("usage.invalid_proxy", message))?;
    Ok(RequestOptions {
        follow_redirects: true,
        connection_timeout: defaults.connection_timeout.min(PHASE_TIMEOUT),
        read_timeout: defaults.read_timeout.min(PHASE_TIMEOUT),
        use_cookie_jar: false,
        max_body_bytes: MAX_SPEC_BYTES,
        ..defaults
    })
}

/// One GET through relay-core's engine (platform TLS, no cookies kept).
async fn fetch(
    app: &AppHandle,
    url: &str,
    options: &RequestOptions,
) -> Result<Vec<u8>, CommandError> {
    let failed = |message: String| CommandError::new("spec.fetch_failed", message);
    let engine = HttpEngine::new().map_err(|error| failed(error.to_string()))?;
    let request = ResolvedRequest {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: vec![
            (
                "User-Agent".to_owned(),
                format!("relay/{}", app.package_info().version),
            ),
            (
                "Accept".to_owned(),
                "application/json, application/yaml;q=0.9, */*;q=0.8".to_owned(),
            ),
        ],
        body: None,
        options: options.clone(),
    };
    let response = tokio::time::timeout(TOTAL_TIMEOUT, engine.send(&request))
        .await
        .map_err(|_| failed(format!("{url} timed out")))?
        .map_err(|error| failed(format!("{url}: {error}")))?;
    if !(200..300).contains(&response.status) {
        return Err(failed(format!("{url} answered {}", response.status)));
    }
    Ok(response.body)
}

fn store(
    workspace: &WorkspaceState,
    change: impl FnOnce(WorkspaceConfig) -> WorkspaceConfig,
) -> Result<(), CommandError> {
    workspace.update_config(change).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", workspace.config_path.display()),
        )
    })
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
