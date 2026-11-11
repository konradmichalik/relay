//! What the app needs from the runner: planning from unsaved text, a session that outlives one
//! Send, `@no-log` ids and missing variables found before anything is sent.

#[path = "runner_support/mod.rs"]
mod support;

use std::path::Path;

use relay_core::engine::HttpEngine;
use relay_core::history::{HistoryStore, Recorder};
use relay_core::report::{CheckStatus, RunSummary};
use relay_core::runner::{Plan, RunOptions, RunSession, Runner, Selector};
use support::{options, start_echo, write};

const FILE: &str = "\
### Login
GET {{host}}/login?__header=Set-Cookie:sess%3Dabc%3B%20Path%3D/

> {% client.global.set(\"token\", \"t-1\"); %}

### Account
# @no-log
GET {{host}}/account?t={{token}}

> {%
client.test(\"token from the earlier send\", () => client.assert(response.body.query.t[0] === \"t-1\"));
client.test(\"cookie from the earlier send\", () => client.assert(response.body.headers.cookie[0] === \"sess=abc\"));
%}
";

fn runner(options: RunOptions) -> Runner<HttpEngine> {
    Runner::new(HttpEngine::new().expect("engine"), options)
}

fn plan(runner: &Runner<HttpEngine>, path: &Path, text: &str, key: &str) -> Plan {
    runner
        .plan_request_text(path, text, &Selector::Key(key.to_owned()))
        .expect("plan")
}

async fn send(runner: &Runner<HttpEngine>, plan: Plan, session: &mut RunSession) -> RunSummary {
    runner.execute_in(plan, session, &mut |_| {}).await
}

#[tokio::test]
async fn globals_and_cookies_persist_across_sends_in_one_session() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let path = write(temp.path(), "api.http", FILE);
    let runner = runner(options(temp.path(), &host));
    let mut session = RunSession::default();

    send(&runner, plan(&runner, &path, FILE, "Login"), &mut session).await;
    let summary = send(&runner, plan(&runner, &path, FILE, "Account"), &mut session).await;

    let checks = &summary.results[0].checks;
    assert_eq!(checks.len(), 2, "{:#?}", summary.results[0]);
    assert!(
        checks.iter().all(|c| c.status == CheckStatus::Passed),
        "{checks:#?}"
    );
}

#[tokio::test]
async fn a_fresh_session_knows_no_globals() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let path = write(temp.path(), "api.http", FILE);
    let runner = runner(options(temp.path(), &host));
    let mut session = RunSession::default();
    send(&runner, plan(&runner, &path, FILE, "Login"), &mut session).await;

    let account = plan(&runner, &path, FILE, "Account");
    assert!(account.missing_variables(&session).is_empty());
    assert_eq!(account.missing_variables(&RunSession::default()), ["token"]);
}

#[test]
fn unsaved_text_is_planned_instead_of_the_file_on_disk() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = write(temp.path(), "api.http", "GET http://h/old\n");
    let runner = runner(options(temp.path(), "http://h"));

    let plan = plan(&runner, &path, "### New\nPOST http://h/new\n", "New");

    assert_eq!(plan.writing_methods(), ["POST"]);
}

#[test]
fn no_log_requests_are_listed_by_result_id() {
    let temp = tempfile::tempdir().expect("tempdir");
    let path = write(temp.path(), "api.http", FILE);
    let runner = runner(options(temp.path(), "http://h"));

    let plan = runner.plan(&[path]).expect("plan");

    assert_eq!(
        plan.no_log_ids().into_iter().collect::<Vec<_>>(),
        ["api.http#Account"]
    );
}

#[tokio::test]
async fn the_recorder_skips_no_log_requests() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let path = write(temp.path(), "api.http", FILE);
    let runner = runner(options(temp.path(), &host));
    let store = HistoryStore::new(temp.path().join("history"));
    let plan = runner.plan(&[path]).expect("plan");
    let mut recorder = Recorder::new(&store, None).skipping(plan.no_log_ids());

    runner
        .execute_with(plan, &mut |event| {
            recorder.observe(&event).expect("record");
        })
        .await;

    assert_eq!(store.list("api.http#Login").expect("list").len(), 1);
    assert!(store.list("api.http#Account").expect("list").is_empty());
}
