//! Pre-request handlers in a run: variable precedence and scope, globals, the view of the
//! request, failures and handler files. Expectations follow what `ijhttp` 2025.2 sent for the
//! same files (`crates/relay-core/src/runner/pre_request.rs`).

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::engine::HttpEngine;
use relay_core::report::{CheckStatus, Outcome, ScriptPhase, exit_code};
use relay_core::runner::{RunSession, Runner, Selector};
use support::{error_kind, options, recorded, run, start_echo, write};

fn failed_checks(summary: &relay_core::report::RunSummary) -> Vec<String> {
    summary
        .results
        .iter()
        .flat_map(|r| &r.checks)
        .filter(|c| c.status == CheckStatus::Failed)
        .map(|c| format!("{}: {}", c.name, c.message.clone().unwrap_or_default()))
        .collect()
}

#[tokio::test]
async fn request_variables_win_over_in_place_and_stay_in_their_request() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "vars.http",
        "@both = in-place\n@viaInPlace = [{{pv}}]\n\n### One\n< {%\n  request.variables.set(\"pv\", \"PV\");\n  request.variables.set(\"both\", \"per-request\");\n  request.variables.set(\"n\", 1.50);\n  client.global.set(\"gl\", \"G\");\n%}\nGET {{host}}/one?pv={{pv}}&both={{both}}&n={{n}}&ip={{viaInPlace}}&gl={{gl}}\n\n> {%\n  client.test(\"query\", () => {\n    const q = response.body.query;\n    client.assert(q.pv[0] === \"PV\", \"pv \" + q.pv);\n    client.assert(q.both[0] === \"per-request\", \"both \" + q.both);\n    client.assert(q.n[0] === \"1.5\", \"n \" + q.n);\n    client.assert(q.ip[0] === \"[]\", \"ip \" + q.ip);\n    client.assert(q.gl[0] === \"G\", \"gl \" + q.gl);\n  });\n%}\n\n### Two\nGET {{host}}/two?gl={{gl}}&pv={{pv}}\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert!(
        failed_checks(&summary).is_empty(),
        "{:?}",
        failed_checks(&summary)
    );
    assert_eq!(summary.results[0].outcome(), Outcome::Passed);
    assert_eq!(summary.results[0].globals_set, ["gl"]);
    assert_eq!(error_kind(&summary, 1), Some("resolve.missing_variable"));
    assert_eq!(recorded(&host).await, 1);
}

#[tokio::test]
async fn the_signed_body_is_the_body_that_is_sent() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "sign.http",
        "< {%\n  const body = request.body.tryGetSubstituted();\n  request.variables.set(\"hash\", crypto.sha256().updateWithText(body).digest().toHex());\n  request.variables.set(\"seenUrl\", request.url.tryGetSubstituted());\n%}\nPOST {{host}}/sign?id={{$uuid}}\nX-Hash: {{hash}}\nX-Seen: {{seenUrl}}\nContent-Type: application/json\n\n{\"id\": \"{{$uuid}}\", \"at\": {{$timestamp}}}\n\n> {%\n  client.test(\"hash\", () => {\n    client.assert(response.body.headers[\"x-hash\"][0] === response.body.bodySha256, \"hash differs\");\n    client.assert(response.body.headers[\"x-seen\"][0].endsWith(response.body.target), \"url differs\");\n  });\n%}\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert!(
        failed_checks(&summary).is_empty(),
        "{:?}",
        failed_checks(&summary)
    );
    assert_eq!(summary.results[0].checks.len(), 1);
}

#[tokio::test]
async fn a_failing_handler_fails_its_request_and_the_run_goes_on() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "fail.http",
        "### Fails\n< {%\n  client.global.set(\"lost\", 1);\n  throw new Error(\"boom\");\n%}\nGET {{host}}/fail\n\n### Next\nGET {{host}}/next\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    let error = summary.results[0].error.as_ref().expect("error");
    assert_eq!(error.kind, "script.exception");
    assert_eq!(error.message, "pre-request handler: line 4: Error: boom");
    assert_eq!(summary.results[0].request, None);
    assert_eq!(summary.results[0].outcome(), Outcome::Failed);
    assert!(summary.results[0].globals_set.is_empty());
    assert_eq!(error_kind(&summary, 1), None);
    assert_eq!(recorded(&host).await, 1);
    assert_eq!(exit_code(&summary), 1);
}

#[tokio::test]
async fn private_values_a_handler_copies_into_the_request_are_masked() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let private = write(
        temp.path(),
        "http-client.private.env.json",
        r#"{"local": {"apiKey": "synthetic-key-123"}}"#,
    );
    let http = write(
        temp.path(),
        "copy.http",
        "### Copy\n< {%\n  request.variables.set(\"t\", request.environment.get(\"apiKey\"));\n%}\nGET {{host}}/copy?k={{t}}\nX-Key: {{t}}\n\n> {%\n  client.test(\"echo\", () => client.assert(false, response.body.query.k[0]));\n%}\n\n### Later\n< {%\n  client.global.set(\"g\", request.environment.get(\"apiKey\"));\n%}\nGET {{host}}/later?g={{g}}\n",
    );
    let mut options = options(temp.path(), &host);
    options.private_env_file = Some(private);

    let summary = run(options, &[http]).await.expect("run");

    let json = relay_core::report::to_json(&summary).to_string();
    let junit = relay_core::report::to_junit(&summary);
    let debug = format!("{summary:?}");
    assert!(json.contains("k=***"), "{json}");
    for (name, text) in [("json", &json), ("junit", &junit), ("debug", &debug)] {
        assert!(!text.contains("synthetic-key-123"), "{name}: {text}");
    }
}

#[tokio::test]
async fn a_failing_handler_also_loses_its_global_headers() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "headers.http",
        "### Fails\n< {%\n  client.global.headers.set(\"X-Lost\", \"1\");\n  throw new Error(\"boom\");\n%}\nGET {{host}}/fail\n\n### Next\nGET {{host}}/next\n\n> {%\n  client.test(\"no header\", () => {\n    client.assert(response.body.headers[\"x-lost\"] === undefined, \"kept\");\n  });\n%}\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert_eq!(error_kind(&summary, 0), Some("script.exception"));
    assert!(
        failed_checks(&summary).is_empty(),
        "{:?}",
        failed_checks(&summary)
    );
}

#[tokio::test]
async fn handler_files_follow_the_trust_rules() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    write(
        temp.path(),
        "outside.js",
        "request.variables.set(\"v\", \"from-file\");\n",
    );
    let workspace = temp.path().join("ws");
    write(
        &workspace,
        "scripts/inside.js",
        "request.variables.set(\"v\", \"inside\");\nnull.x;\n",
    );
    let http = write(
        &workspace,
        "files.http",
        "### Outside\n< ../outside.js\nGET {{host}}/outside?v={{v}}\n\n### Inside\n< scripts/inside.js\nGET {{host}}/inside?v={{v}}\n",
    );

    let blocked = run(options(&workspace, &host), std::slice::from_ref(&http))
        .await
        .expect("run");
    assert_eq!(
        error_kind(&blocked, 0),
        Some("resolve.path_outside_workspace")
    );
    let inside = blocked.results[1].error.as_ref().expect("inside fails");
    assert_eq!(inside.kind, "script.exception");
    let location = inside.script_location.as_ref().expect("handler file");
    assert_eq!(location.file, "scripts/inside.js");
    assert_eq!(location.line, Some(2));

    let mut allowed = options(&workspace, &host);
    allowed.allow_outside_workspace = true;
    let summary = run(allowed, &[http]).await.expect("run");
    assert_eq!(error_kind(&summary, 0), None);
    assert_eq!(recorded(&host).await, 1);
}

#[tokio::test]
async fn no_redirect_still_applies() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "redirect.http",
        "# @no-redirect\n< {% request.variables.set(\"to\", \"/elsewhere\"); %}\nGET {{host}}/r?__status=302&__header=Location:{{to}}\n\n> {% client.test(\"302\", () => client.assert(response.status === 302)); %}\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert!(
        failed_checks(&summary).is_empty(),
        "{:?}",
        failed_checks(&summary)
    );
    assert_eq!(recorded(&host).await, 1);
}

#[tokio::test]
async fn the_app_check_counts_variables_a_pre_request_handler_sets() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let text = "< {%\n  request.variables.set(\"sig\", \"s\");\n  client.global.set(\"tok\", \"t\");\n%}\nGET {{host}}/x?sig={{sig}}&tok={{tok}}&other={{other}}\n";
    let http = write(temp.path(), "app.http", text);
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        options(temp.path(), &host),
    );

    let plan = runner.plan_request(&http, &Selector::Only).expect("plan");

    assert_eq!(plan.missing_variables(&RunSession::default()), ["other"]);
}

#[tokio::test]
async fn the_app_check_compares_the_root_of_a_path_reference() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let text = "< {%\n  request.variables.set(\"user\", {id: 1});\n  client.global.set(\"list\", [1]);\n%}\nGET {{host}}/x?id={{user.id}}&first={{ list[0] }}&other={{other.id}}\n";
    let http = write(temp.path(), "app.http", text);
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        options(temp.path(), &host),
    );

    let plan = runner.plan_request(&http, &Selector::Only).expect("plan");

    assert_eq!(plan.missing_variables(&RunSession::default()), ["other.id"]);
}

#[tokio::test]
async fn response_handlers_read_the_request_variables_of_their_request() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = write(
        temp.path(),
        "read.http",
        "@inplace = IP\n\n### One\n< {%\n  request.variables.set(\"pv\", \"PV\");\n  request.variables.set(\"num\", 42);\n  request.variables.set(\"obj\", { a: [1] });\n  request.variables.set(\"nl\", null);\n%}\nGET {{host}}/one?pv={{pv}}\n\n> {%\n  const v = request.variables;\n  client.test(\"values\", () => {\n    client.assert(v.get(\"pv\") === \"PV\", \"pv \" + v.get(\"pv\"));\n    client.assert(v.get(\"num\") === 42, \"num \" + v.get(\"num\"));\n    client.assert(v.get(\"obj\").a[0] === 1, \"obj\");\n    client.assert(v.get(\"obj\") === v.get(\"obj\"), \"same object\");\n    client.assert(v.get(\"nl\") === \"null\", \"null as text \" + typeof v.get(\"nl\"));\n    client.assert(v.get(\"inplace\") === null, \"in-place \" + v.get(\"inplace\"));\n    client.assert(v.get(\"host\") === null, \"env \" + v.get(\"host\"));\n    client.assert(v.get(\"unknown\") === null, \"unknown \" + v.get(\"unknown\"));\n    client.assert(typeof v.set === \"undefined\", \"set \" + typeof v.set);\n  });\n%}\n\n### Two\nGET {{host}}/two\n\n> {% client.test(\"other request\", () => client.assert(request.variables.get(\"pv\") === null, \"pv\")); %}\n",
    );

    let summary = run(options(temp.path(), &host), &[http])
        .await
        .expect("run");

    assert!(
        failed_checks(&summary).is_empty(),
        "{:?}",
        failed_checks(&summary)
    );
    assert_eq!(error_kind(&summary, 0), None);
    assert_eq!(error_kind(&summary, 1), None);
    assert_eq!(summary.results[0].checks.len(), 1);
    assert_eq!(summary.results[1].checks.len(), 1);
}

#[tokio::test]
async fn a_nested_private_value_a_handler_logs_is_masked() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let private = write(
        temp.path(),
        "http-client.private.env.json",
        r#"{"local": {"credentials": {"token": "s3cr3t-nested-value"}}}"#,
    );
    let http = write(
        temp.path(),
        "nested.http",
        "### Nested\n< {%\n  console.log(\"token\", request.environment.get(\"credentials\").token);\n%}\nGET {{host}}/nested\n",
    );
    let mut options = options(temp.path(), &host);
    options.private_env_file = Some(private);

    let summary = run(options, &[http]).await.expect("run");

    let logs: Vec<&str> = summary.results[0]
        .logs
        .iter()
        .map(|log| log.message.as_str())
        .collect();
    assert_eq!(logs, ["token ***"]);
}

#[tokio::test]
async fn handler_logs_are_kept_in_order_and_masked() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let private = write(
        temp.path(),
        "http-client.private.env.json",
        r#"{"local": {"secret": "s3cr3t-value"}}"#,
    );
    let http = write(
        temp.path(),
        "logs.http",
        "### Logs\n< {%\n  client.log(\"pre\", 1);\n  console.log(\"token\", request.environment.get(\"secret\"));\n%}\nGET {{host}}/logs\n\n> {%\n  client.log(\"status\", response.status);\n  console.log({ a: 1 });\n%}\n\n### Fails\n< {%\n  client.log(\"before \" + request.environment.get(\"secret\"));\n  throw new Error(\"boom\");\n%}\nGET {{host}}/fails\n",
    );
    let mut options = options(temp.path(), &host);
    options.private_env_file = Some(private);

    let summary = run(options, &[http]).await.expect("run");

    let logs = |index: usize| -> Vec<(ScriptPhase, String)> {
        summary.results[index]
            .logs
            .iter()
            .map(|log| (log.handler, log.message.clone()))
            .collect()
    };
    assert_eq!(
        logs(0),
        [
            (ScriptPhase::PreRequest, "pre 1".to_owned()),
            (ScriptPhase::PreRequest, "token ***".to_owned()),
            (ScriptPhase::Response, "status 200".to_owned()),
            (ScriptPhase::Response, r#"{"a":1}"#.to_owned()),
        ]
    );
    assert_eq!(error_kind(&summary, 1), Some("script.exception"));
    assert_eq!(
        logs(1),
        [(ScriptPhase::PreRequest, "before ***".to_owned())]
    );
}
