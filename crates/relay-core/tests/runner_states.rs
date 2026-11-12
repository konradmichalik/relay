//! What a run reports for the app's states (concept §6.7): the live phase, the phase a request
//! timed out in, the redirect chain, where a handler file failed and values given for one send.

#[path = "runner_support/mod.rs"]
mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;

use relay_core::engine::{HttpEngine, Phase};
use relay_core::report::{CheckStatus, to_json};
use relay_core::runner::{RunEvent, RunOptions, RunSession, Runner};
use serde_json::{Value, json};
use support::{start_echo, write};

const SECRET: &str = "s3cret-token";

async fn events(options: RunOptions, files: &[PathBuf]) -> Vec<RunEvent> {
    let runner = Runner::new(HttpEngine::new().expect("engine"), options);
    let plan = runner.plan(files).expect("plan");
    let mut seen = Vec::new();
    runner
        .execute_with(plan, &mut |event| seen.push(event))
        .await;
    seen
}

fn json_of(event: &RunEvent) -> Value {
    serde_json::to_value(event).expect("serialize")
}

fn of_type<'a>(events: &'a [RunEvent], wanted: &str) -> Vec<&'a RunEvent> {
    events
        .iter()
        .filter(|event| json_of(event)["type"] == wanted)
        .collect()
}

fn with_private_secret(options: RunOptions, dir: &std::path::Path) -> RunOptions {
    let private = write(
        dir,
        "http-client.private.env.json",
        &format!(r#"{{"local": {{"secret": "{SECRET}"}}}}"#),
    );
    RunOptions {
        private_env_file: Some(private),
        ..options
    }
}

#[tokio::test]
async fn each_phase_a_request_enters_is_reported_before_the_response() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "api.http", "### One\nGET {{host}}/one\n");

    let events = events(support::options(temp.path(), &host), &[file]).await;

    let types: Vec<String> = events
        .iter()
        .map(|event| json_of(event)["type"].as_str().expect("type").to_owned())
        .collect();
    assert_eq!(
        types,
        [
            "runStarted",
            "requestStarted",
            "requestPhase",
            "requestPhase",
            "requestPhase",
            "requestPhase",
            "responseReceived",
            "requestFinished",
            "runFinished",
        ]
    );
    let phases: Vec<Value> = of_type(&events, "requestPhase")
        .into_iter()
        .map(json_of)
        .collect();
    assert_eq!(
        phases,
        [
            json!({"type": "requestPhase", "id": "api.http#One", "phase": "dns"}),
            json!({"type": "requestPhase", "id": "api.http#One", "phase": "connect"}),
            json!({"type": "requestPhase", "id": "api.http#One", "phase": "first_byte"}),
            json!({"type": "requestPhase", "id": "api.http#One", "phase": "download"}),
        ]
    );
}

#[tokio::test]
async fn a_timeout_names_the_phase_in_the_result_and_the_report() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "slow.http",
        "# @timeout 100ms\nGET {{host}}/slow?__delay=2000\n",
    );

    let summary = support::run(support::options(temp.path(), &host), &[file])
        .await
        .expect("run");

    let error = summary.results[0].error.as_ref().expect("error");
    assert_eq!(error.kind, "transport.timeout");
    assert_eq!(error.phase, Some(Phase::FirstByte));
    let report = to_json(&summary);
    assert_eq!(report["results"][0]["error"]["phase"], "first_byte");
}

#[tokio::test]
async fn errors_without_a_phase_or_location_leave_both_keys_out() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "bad.http", "GET {{host}}/{{nope}}\n");

    let summary = support::run(support::options(temp.path(), "http://h"), &[file])
        .await
        .expect("run");

    let error = &to_json(&summary)["results"][0]["error"];
    assert_eq!(error["kind"], "resolve.missing_variable");
    assert!(error.get("phase").is_none(), "{error}");
    assert!(error.get("location").is_none(), "{error}");
}

#[tokio::test]
async fn followed_redirects_are_listed_with_masked_urls() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "redirect.http",
        "### Hop\nGET {{host}}/start/{{secret}}?__status=302&__header=Location:/middle/{{secret}}?__status=307%26__header=Location:/end\n",
    );
    let options = with_private_secret(support::options(temp.path(), &host), temp.path());

    let events = events(options, &[file]).await;

    let received = json_of(of_type(&events, "responseReceived")[0]);
    let redirects = &received["response"]["redirects"];
    assert_eq!(received["response"]["status"], 200);
    assert_eq!(redirects.as_array().map(Vec::len), Some(2), "{redirects}");
    assert_eq!(redirects[0]["status"], 302);
    assert_eq!(redirects[1]["status"], 307);
    let first = redirects[0]["url"].as_str().expect("url");
    assert!(first.starts_with(&format!("{host}/start/***?")), "{first}");
    assert!(!first.contains(SECRET), "{first}");
    let second = redirects[1]["url"].as_str().expect("url");
    assert!(
        second.starts_with(&format!("{host}/middle/***?")),
        "{second}"
    );
    assert_eq!(redirects[0]["location"], second);
    assert!(!received.to_string().contains(SECRET), "{received}");
    assert_eq!(redirects[1]["location"], format!("{host}/end"));
}

#[tokio::test]
async fn no_redirect_keeps_the_redirect_response_and_lists_no_hops() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "redirect.http",
        "# @no-redirect\nGET {{host}}/start?__status=302&__header=Location:/next\n",
    );

    let events = events(support::options(temp.path(), &host), &[file]).await;

    let received = json_of(of_type(&events, "responseReceived")[0]);
    assert_eq!(received["response"]["status"], 302);
    assert_eq!(received["response"]["redirects"], json!([]));
}

#[tokio::test]
async fn an_error_in_a_handler_file_names_the_file_and_line() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    // The trust root is the repository, so a handler beside the file's folder is allowed.
    std::fs::create_dir(temp.path().join(".git")).expect("repository");
    write(
        temp.path(),
        "checks/fail.js",
        "const ok = 1;\nthrow new Error(\"boom\");\n",
    );
    let file = write(
        temp.path(),
        "api/handler.http",
        "GET {{host}}/x\n\n> ../checks/fail.js\n",
    );

    let summary = support::run(support::options(temp.path(), &host), &[file])
        .await
        .expect("run");

    let error = summary.results[0].error.as_ref().expect("error");
    assert_eq!(error.kind, "script.exception");
    let report = to_json(&summary);
    assert_eq!(
        report["results"][0]["error"]["location"],
        json!({"file": "checks/fail.js", "line": 2})
    );
}

#[tokio::test]
async fn an_error_in_an_inline_handler_has_no_location() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(
        temp.path(),
        "inline.http",
        "GET {{host}}/x\n\n> {%\nthrow new Error(\"boom\");\n%}\n",
    );

    let summary = support::run(support::options(temp.path(), &host), &[file])
        .await
        .expect("run");

    let error = &to_json(&summary)["results"][0]["error"];
    assert_eq!(error["kind"], "script.exception");
    assert!(error.get("location").is_none(), "{error}");
}

const ONCE: &str = "@token = inline-value\nGET {{host}}/x?token={{token}}&missing={{missing}}\n\n> {%\nclient.test(\"once\", () => client.assert(response.body.query.token[0] === \"once-value-1\" && response.body.query.missing[0] === \"given-once\"));\n%}\n";

fn once_values() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("token".to_owned(), "once-value-1".to_owned()),
        ("missing".to_owned(), "given-once".to_owned()),
    ])
}

#[tokio::test]
async fn once_values_win_over_every_source_and_are_masked() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "once.http", ONCE);
    let options = RunOptions {
        once_values: once_values(),
        ..support::options(temp.path(), &host)
    };

    let summary = support::run(options, &[file]).await.expect("run");

    let result = &summary.results[0];
    assert_eq!(result.error, None, "{result:#?}");
    assert_eq!(result.checks[0].status, CheckStatus::Passed, "{result:#?}");
    let url = &result.request.as_ref().expect("request").url;
    assert!(url.contains("token=***"), "{url}");
    assert!(!url.contains("once-value-1"), "{url}");
}

#[tokio::test]
async fn once_values_count_as_defined_before_sending() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "once.http", ONCE);
    let without = Runner::new(
        HttpEngine::new().expect("engine"),
        support::options(temp.path(), &host),
    );
    let with = Runner::new(
        HttpEngine::new().expect("engine"),
        RunOptions {
            once_values: once_values(),
            ..support::options(temp.path(), &host)
        },
    );
    let session = RunSession::default();

    let missing_without = without
        .plan(std::slice::from_ref(&file))
        .expect("plan")
        .missing_variables(&session);
    let missing_with = with
        .plan(&[file])
        .expect("plan")
        .missing_variables(&session);

    assert_eq!(missing_without, ["missing"]);
    assert!(missing_with.is_empty(), "{missing_with:?}");
}
