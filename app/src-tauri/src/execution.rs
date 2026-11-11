//! Runs a plan on its own thread and forwards its events: bodies into the body store, finished
//! requests into history (except `# @no-log`), every event to the view. Cancelling drops the
//! request in flight, which the core alone would only stop between requests (concept §6.7,
//! "Sending ... cancel with ⎋").

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use relay_core::engine::HttpEngine;
use relay_core::history::Recorder;
use relay_core::report::{Outcome, RequestResult, RunSummary};
use relay_core::runner::{CancelToken, Plan, ReceivedResponse, RunEvent, Runner};

use crate::body_store::{Body, BodyStore};
use crate::dto::LastRun;
use crate::state::{WorkspaceState, lock};

/// How often a running plan looks at its cancel token.
const CANCEL_POLL: Duration = Duration::from_millis(50);

pub struct Job {
    pub run_id: String,
    pub runner: Runner<HttpEngine>,
    pub plan: Plan,
    pub workspace: Arc<WorkspaceState>,
    pub bodies: Arc<Mutex<BodyStore>>,
    pub environment: Option<String>,
    pub cancel: CancelToken,
}

/// Starts `job` on a new thread; `emit` gets every event, `done` runs after the last one.
pub fn spawn(
    job: Job,
    emit: impl FnMut(RunEvent) + Send + 'static,
    done: impl FnOnce() + Send + 'static,
) {
    std::thread::spawn(move || {
        execute(job, emit);
        done();
    });
}

fn execute(job: Job, emit: impl FnMut(RunEvent) + Send) {
    let Job {
        run_id,
        runner,
        plan,
        workspace,
        bodies,
        environment,
        cancel,
    } = job;
    let started_at = SystemTime::now();
    let clock = Instant::now();
    let recorder =
        Recorder::new(&workspace.history, environment.clone()).skipping(plan.no_log_ids());
    let mut collector = Collector {
        run_id: &run_id,
        workspace: &workspace,
        bodies: &bodies,
        recorder,
        emit,
        planned: 0,
        results: Vec::new(),
        failed_files: HashSet::new(),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("relay: cannot start a run: {error}");
            collector.finish_cancelled(environment, started_at, clock);
            return;
        }
    };
    let mut session = lock(&workspace.session);
    let finished = runtime.block_on(async {
        let mut sink = |event: RunEvent| collector.handle(event);
        tokio::select! {
            biased;
            _ = runner.execute_in(plan, &mut session, &mut sink) => true,
            () = cancelled(&cancel) => false,
        }
    });
    drop(session);
    if !finished {
        collector.finish_cancelled(environment, started_at, clock);
    }
}

async fn cancelled(token: &CancelToken) {
    while !token.is_cancelled() {
        tokio::time::sleep(CANCEL_POLL).await;
    }
}

struct Collector<'a, F> {
    run_id: &'a str,
    workspace: &'a WorkspaceState,
    bodies: &'a Mutex<BodyStore>,
    recorder: Recorder<'a>,
    emit: F,
    planned: usize,
    results: Vec<RequestResult>,
    /// Files with a request that did not pass in this run.
    failed_files: HashSet<PathBuf>,
}

impl<F: FnMut(RunEvent)> Collector<'_, F> {
    fn handle(&mut self, event: RunEvent) {
        match &event {
            RunEvent::RunStarted { requests } => self.planned = requests.len(),
            RunEvent::ResponseReceived { id, response } => {
                lock(self.bodies).insert(self.run_id, id, body(response));
            }
            RunEvent::RequestFinished { result } => self.finished(result),
            _ => {}
        }
        if let Err(error) = self.recorder.observe(&event) {
            eprintln!("relay: history not written: {error}");
        }
        (self.emit)(event);
    }

    fn finished(&mut self, result: &RequestResult) {
        let file = self.workspace.root.join(&result.file);
        let passed = result.outcome() == Outcome::Passed;
        if !passed {
            self.failed_files.insert(file.clone());
        }
        let glyph = if self.failed_files.contains(&file) {
            LastRun::Failed
        } else {
            LastRun::Passed
        };
        lock(&self.workspace.last_run).insert(file, glyph);
        self.results.push(result.clone());
    }

    /// The core's `runFinished` for a run whose request in flight was dropped.
    fn finish_cancelled(
        &mut self,
        environment: Option<String>,
        started_at: SystemTime,
        clock: Instant,
    ) {
        let summary = RunSummary {
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            started_at,
            duration: clock.elapsed(),
            environment,
            workspace: self.workspace.root.clone(),
            results: std::mem::take(&mut self.results),
            cancelled: true,
            not_run: 0,
        };
        let not_run = self.planned.saturating_sub(summary.results.len());
        (self.emit)(RunEvent::RunFinished {
            summary: Box::new(RunSummary { not_run, ..summary }),
        });
    }
}

fn body(response: &ReceivedResponse) -> Body {
    Body {
        content_type: response
            .headers
            .iter()
            .find(|(name, _)| name == "content-type")
            .map(|(_, value)| value.clone()),
        bytes: response.body.clone(),
    }
}
