use std::path::{Path, PathBuf};
use std::sync::Arc;

use relay_core::RequestOptions;
use relay_core::engine::HttpEngine;
use relay_core::report::to_junit;
use relay_core::runner::{
    CancelToken, Plan, ProductionPattern, RunError, RunEvent, RunOptions, Runner, Selector,
    collect_http_files, trust_needs, writing_summary,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use super::app::network_settings_in;
use super::spec_check;
use crate::dto::{CommandError, RunPaths, SendRequest, StartError, StartResult};
use crate::execution::{self, Job};
use crate::run_command::RunCommand;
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
    let request_defaults = match network_defaults(&state) {
        Ok(defaults) => defaults,
        Err(error) => return Ok(error.into()),
    };
    let spec = spec_check::spec_for_request(
        &workspace,
        Path::new(&request.path),
        &request.text,
        request.index,
        environment.clone(),
    );
    let options = RunOptions {
        once_values: request.once_values,
        request_defaults,
        ..spec_check::with_spec(run_options(&workspace, environment.clone(), &cancel), spec)
    };
    let runner = match runner(options) {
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
        false,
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
    let request_defaults = match network_defaults(&state) {
        Ok(defaults) => defaults,
        Err(error) => return Ok(error.into()),
    };
    let spec = spec_check::loaded_spec(&workspace);
    let options = RunOptions {
        bail: request.bail,
        request_defaults,
        ..spec_check::with_spec(run_options(&workspace, environment.clone(), &cancel), spec)
    };
    let runner = match runner(options) {
        Ok(runner) => runner,
        Err(error) => return Ok(error.into()),
    };
    let plan = match plan_paths(&runner, &request) {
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
        true,
    ))
}

/// The `relay run` command line equivalent to running `request` from the app. `requests` has
/// no CLI equivalent and is left out; the command covers the full paths.
#[tauri::command]
pub async fn run_command(
    state: State<'_, AppState>,
    request: RunPaths,
) -> Result<String, CommandError> {
    let workspace = open_workspace(&state)?;
    let paths: Vec<PathBuf> = request.paths.iter().map(PathBuf::from).collect();
    let needs = if lock(&workspace.config).trusted {
        let files = collect_http_files(&paths)
            .map_err(|error| CommandError::new(error.kind(), error.to_string()))?;
        Some(trust_needs(&files))
    } else {
        None
    };
    Ok(RunCommand {
        root: &workspace.root,
        paths: &paths,
        environment: request.environment.as_deref(),
        bail: request.bail,
        confirmed_production: request.confirmed_production,
        trust: needs.as_ref(),
        network: &network_settings_in(state.data_dir()),
    }
    .render())
}

/// Writes the `JUnit` report of a finished run (as `relay run --report junit` writes it) to a
/// path picked in a save dialog; `None` when the dialog was cancelled.
#[tauri::command]
pub async fn export_junit(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Option<String>, CommandError> {
    let summary = state.report(&run_id).ok_or_else(|| {
        CommandError::new(
            "usage.unknown_run",
            format!("no finished run `{run_id}` is kept"),
        )
    })?;
    // Blocking is fine: async commands run off the main thread, which shows the dialog.
    let picked = app
        .dialog()
        .file()
        .set_file_name("report.xml")
        .blocking_save_file()
        .and_then(|path| path.into_path().ok());
    let Some(path) = picked else {
        return Ok(None);
    };
    std::fs::write(&path, to_junit(&summary)).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", path.display()),
        )
    })?;
    Ok(Some(path.display().to_string()))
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

/// Settings › Network for one run or send; a stored manual proxy that no longer parses (edited
/// by hand) refuses it instead of silently going direct.
fn network_defaults(state: &AppState) -> Result<RequestOptions, StartError> {
    network_settings_in(state.data_dir())
        .request_defaults()
        .map_err(|message| StartError::new("usage.invalid_proxy", message))
}

fn runner(options: RunOptions) -> Result<Runner<HttpEngine>, StartError> {
    let engine =
        HttpEngine::new().map_err(|error| StartError::new("transport.setup", error.to_string()))?;
    Ok(Runner::new(engine, options))
}

/// Trusted workspaces may read `$env.*` and files outside the root; untrusted ones keep the
/// defaults of `relay run` (concept §12.1). Without a spec: `send` and `runPaths` add it.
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

/// Files and folders expanded like `relay run`, restricted to `request.requests` when given.
fn plan_paths(runner: &Runner<HttpEngine>, request: &RunPaths) -> Result<Plan, RunError> {
    let paths: Vec<PathBuf> = request.paths.iter().map(PathBuf::from).collect();
    let files = collect_http_files(&paths)?;
    if files.is_empty() {
        return Err(RunError::NoRequests { paths });
    }
    let plan = runner.plan(&files)?;
    match request.requests.as_deref() {
        None => Ok(plan),
        Some([]) => Err(RunError::NoRequests { paths }),
        Some(ids) => plan.restrict(ids),
    }
}

/// Registers `job` (its `run_id` is assigned here) and starts it on its own thread. With
/// `keep_report`, the summary stays in the app state for the `JUnit` export.
fn start(
    app: &AppHandle,
    state: &AppState,
    job: Job,
    on_event: Channel<RunEvent>,
    keep_report: bool,
) -> StartResult {
    let run_id = state.register_run(job.cancel.clone());
    let job = Job {
        run_id: run_id.clone(),
        ..job
    };
    let reports = app.clone();
    let reported = run_id.clone();
    let emit = move |event: RunEvent| {
        // Kept before the event goes out, so an export right after `runFinished` finds it.
        if keep_report && let RunEvent::RunFinished { summary } = &event {
            reports
                .state::<AppState>()
                .keep_report(&reported, (**summary).clone());
        }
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

    fn run_paths(dir: &Path, requests: Option<&[&str]>) -> RunPaths {
        RunPaths {
            paths: vec![dir.display().to_string()],
            environment: None,
            confirmed_production: false,
            requests: requests.map(methods),
            bail: false,
        }
    }

    #[test]
    fn a_run_is_restricted_to_the_requested_ids() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::write(
            dir.path().join("a.http"),
            "### Read\nGET http://h/a\n\n### Write\nPOST http://h/b\n",
        )
        .expect("write");
        let root = dir.path().canonicalize().expect("root");
        let runner = runner(RunOptions::new(root.clone())).expect("runner");
        let plan_for = |ids| plan_paths(&runner, &run_paths(&root, ids));

        let all = plan_for(None).expect("all");
        let read = plan_for(Some(&["a.http#Read"])).expect("read");
        let unknown = plan_for(Some(&["a.http#Gone"])).err().map(|e| e.kind());
        let empty = plan_for(Some(&[])).err().map(|e| e.kind());

        assert_eq!(
            (
                all.writing_methods(),
                read.writing_methods(),
                unknown,
                empty
            ),
            (
                methods(&["POST"]),
                Vec::new(),
                Some("usage.unknown_request"),
                Some("usage.no_requests")
            )
        );
    }

    #[test]
    fn missing_variables_are_named() {
        assert!(missing_variables(Vec::new(), Some("local")).is_none());
        let error = missing_variables(methods(&["token", "host"]), Some("local")).expect("refused");
        assert_eq!(error.kind, "resolve.missing_variable");
        assert_eq!(error.missing_variables, Some(methods(&["token", "host"])));
    }
}
