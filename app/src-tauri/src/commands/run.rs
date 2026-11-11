use std::path::{Path, PathBuf};
use std::sync::Arc;

use relay_core::engine::HttpEngine;
use relay_core::runner::{
    CancelToken, Plan, ProductionPattern, RunError, RunEvent, RunOptions, Runner, Selector,
    collect_http_files, writing_summary,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::dto::{CommandError, RunPaths, SendRequest, StartError, StartResult};
use crate::execution::{self, Job};
use crate::state::{AppState, WorkspaceState, lock};

/// Sends the request at `index` of the unsaved `text`. Refusals (production guard, missing
/// variables, usage errors) return `started: false` and send nothing.
#[tauri::command]
pub async fn send(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SendRequest,
    on_event: Channel<RunEvent>,
) -> Result<StartResult, CommandError> {
    let workspace = open_workspace(&state)?;
    let environment = request.environment.clone();
    let cancel = CancelToken::default();
    let runner = match runner(&workspace, environment.clone(), &cancel) {
        Ok(runner) => runner,
        Err(error) => return Ok(error.into()),
    };
    let selector = Selector::Key(request.index.to_string());
    let plan = match runner.plan_request_text(Path::new(&request.path), &request.text, &selector) {
        Ok(plan) => plan,
        Err(error) => return Ok(start_error(&error).into()),
    };
    if let Some(error) = refusal(
        &plan,
        &workspace,
        environment.as_deref(),
        request.confirmed_production,
    ) {
        return Ok(error.into());
    }
    Ok(start(
        &app,
        &state,
        Job {
            run_id: String::new(),
            runner,
            plan,
            workspace,
            bodies: Arc::clone(&state.bodies),
            environment,
            cancel,
        },
        on_event,
    ))
}

/// Runs files and folders in order, as `relay run` does, in the window's session.
#[tauri::command]
pub async fn run_paths(
    app: AppHandle,
    state: State<'_, AppState>,
    request: RunPaths,
    on_event: Channel<RunEvent>,
) -> Result<StartResult, CommandError> {
    let workspace = open_workspace(&state)?;
    let environment = request.environment.clone();
    let cancel = CancelToken::default();
    let runner = match runner(&workspace, environment.clone(), &cancel) {
        Ok(runner) => runner,
        Err(error) => return Ok(error.into()),
    };
    let paths: Vec<PathBuf> = request.paths.iter().map(PathBuf::from).collect();
    let plan = match collect_http_files(&paths).and_then(|files| {
        if files.is_empty() {
            Err(RunError::NoRequests { paths })
        } else {
            runner.plan(&files)
        }
    }) {
        Ok(plan) => plan,
        Err(error) => return Ok(start_error(&error).into()),
    };
    let pattern = lock(&workspace.config).production_pattern();
    if let Some(error) = production_guard(
        environment.as_deref(),
        &pattern,
        plan.writing_methods(),
        request.confirmed_production,
    ) {
        return Ok(error.into());
    }
    Ok(start(
        &app,
        &state,
        Job {
            run_id: String::new(),
            runner,
            plan,
            workspace,
            bodies: Arc::clone(&state.bodies),
            environment,
            cancel,
        },
        on_event,
    ))
}

/// Stops the run; the request in flight is dropped and `runFinished` reports `cancelled`.
#[tauri::command]
pub async fn cancel_run(state: State<'_, AppState>, run_id: String) -> Result<(), CommandError> {
    state.cancel_run(&run_id);
    Ok(())
}

pub fn open_workspace(state: &AppState) -> Result<Arc<WorkspaceState>, CommandError> {
    state
        .workspace()
        .ok_or_else(|| CommandError::new("usage.no_workspace", "no workspace is open"))
}

/// Trusted workspaces may read `$env.*` and files outside the root; untrusted ones keep the
/// defaults of `relay run` (concept §12.1).
fn runner(
    workspace: &WorkspaceState,
    environment: Option<String>,
    cancel: &CancelToken,
) -> Result<Runner<HttpEngine>, StartError> {
    let engine =
        HttpEngine::new().map_err(|error| StartError::new("transport.setup", error.to_string()))?;
    Ok(Runner::new(
        engine,
        run_options(workspace, environment, cancel),
    ))
}

pub fn run_options(
    workspace: &WorkspaceState,
    environment: Option<String>,
    cancel: &CancelToken,
) -> RunOptions {
    lock(&workspace.config).apply_trust(RunOptions {
        environment,
        cancel: cancel.clone(),
        ..RunOptions::new(workspace.root.clone())
    })
}

fn refusal(
    plan: &Plan,
    workspace: &WorkspaceState,
    environment: Option<&str>,
    confirmed: bool,
) -> Option<StartError> {
    let pattern = lock(&workspace.config).production_pattern();
    production_guard(environment, &pattern, plan.writing_methods(), confirmed).or_else(|| {
        // A run in progress holds the session; its requests report missing variables themselves.
        let session = workspace.session.try_lock().ok()?;
        missing_variables(plan.missing_variables(&session), environment)
    })
}

/// Registers `job` (its `run_id` is assigned here) and starts it on its own thread.
fn start(app: &AppHandle, state: &AppState, job: Job, on_event: Channel<RunEvent>) -> StartResult {
    let run_id = state.register_run(job.cancel.clone());
    let job = Job {
        run_id: run_id.clone(),
        ..job
    };
    let emit = move |event: RunEvent| {
        if let Err(error) = on_event.send(event) {
            eprintln!("relay: run event not delivered: {error}");
        }
    };
    let app = app.clone();
    let finished = run_id.clone();
    execution::spawn(job, emit, move || {
        app.state::<AppState>().finish_run(&finished);
    });
    StartResult::started(run_id)
}

fn start_error(error: &RunError) -> StartError {
    StartError::new(error.kind(), error.to_string())
}

/// Concept §6.3: writing methods in a production environment need `⇧⌘↵` first.
pub fn production_guard(
    environment: Option<&str>,
    pattern: &ProductionPattern,
    methods: Vec<String>,
    confirmed: bool,
) -> Option<StartError> {
    let environment = environment.filter(|name| pattern.matches(name))?;
    if confirmed || methods.is_empty() {
        return None;
    }
    let message = format!(
        "{} to production environment \"{environment}\" need confirmation",
        writing_summary(&methods)
    );
    let kind = RunError::ProductionConfirmationRequired {
        environment: environment.to_owned(),
        methods: Vec::new(),
        declined: false,
    }
    .kind();
    Some(StartError {
        writing_methods: Some(methods),
        ..StartError::new(kind, message)
    })
}

pub fn missing_variables(names: Vec<String>, environment: Option<&str>) -> Option<StartError> {
    if names.is_empty() {
        return None;
    }
    let quoted: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    let message = match environment {
        Some(environment) => format!(
            "not defined in environment \"{environment}\": {}",
            quoted.join(", ")
        ),
        None => format!("not defined without an environment: {}", quoted.join(", ")),
    };
    Some(StartError {
        missing_variables: Some(names),
        ..StartError::new("resolve.missing_variable", message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn methods(list: &[&str]) -> Vec<String> {
        list.iter().map(|m| (*m).to_owned()).collect()
    }

    #[test]
    fn writing_requests_in_production_need_confirmation() {
        let pattern = ProductionPattern::default();
        let error = production_guard(
            Some("prod-eu"),
            &pattern,
            methods(&["POST", "DELETE"]),
            false,
        )
        .expect("refused");
        assert_eq!(error.kind, "usage.production_confirmation_required");
        assert_eq!(error.writing_methods, Some(methods(&["POST", "DELETE"])));
        assert!(
            error.message.contains("2 writing requests (POST, DELETE)"),
            "{}",
            error.message
        );
    }

    #[test]
    fn confirmation_reading_requests_and_other_environments_pass() {
        let pattern = ProductionPattern::default();
        assert!(production_guard(Some("production"), &pattern, methods(&["POST"]), true).is_none());
        assert!(production_guard(Some("production"), &pattern, Vec::new(), false).is_none());
        assert!(production_guard(Some("staging"), &pattern, methods(&["POST"]), false).is_none());
        assert!(production_guard(None, &pattern, methods(&["POST"]), false).is_none());
    }

    #[test]
    fn missing_variables_are_named() {
        assert!(missing_variables(Vec::new(), Some("local")).is_none());
        let error = missing_variables(methods(&["token", "host"]), Some("local")).expect("refused");
        assert_eq!(error.kind, "resolve.missing_variable");
        assert_eq!(error.missing_variables, Some(methods(&["token", "host"])));
    }
}
