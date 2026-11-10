//! `client.global.headers`, `client.exit()` and `request.environment`, as observed in `ijhttp`
//! 2025.2 (see `script/mod.rs`).

#[path = "script_support/mod.rs"]
mod support;

use relay_core::script::{CheckFailure, Globals, ScriptErrorKind};
use serde_json::json;
use support::{FIRST_LINE, globals, pairs, run, run_session};

#[test]
fn global_headers_set_replaces_by_name_and_keeps_order() {
    let outcome = run_session(
        "client.global.headers.set(\"X-Multi\", \"m1\");\n\
         client.global.headers.set(\"X-Global\", 1);\n\
         client.global.headers.set(\"x-multi\", \"m2\");",
        &pairs(&[("X-Earlier", "e")]),
        &Globals::new(),
    );
    assert_eq!(outcome.error, None);
    assert_eq!(
        outcome.global_headers,
        pairs(&[("X-Earlier", "e"), ("X-Global", "1"), ("x-multi", "m2")])
    );
}

#[test]
fn global_headers_clear_removes_one_name() {
    let outcome = run_session(
        "client.global.headers.clear(\"x-earlier\");",
        &pairs(&[("X-Earlier", "e"), ("X-Other", "o")]),
        &Globals::new(),
    );
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.global_headers, pairs(&[("X-Other", "o")]));
}

#[test]
fn global_headers_survive_a_failing_handler_and_clear_all() {
    let outcome = run_session(
        "client.global.headers.set(\"X-Failing\", \"1\");\nclient.global.clearAll();\nthrow new Error(\"boom\");",
        &[],
        &Globals::new(),
    );
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::Exception)
    );
    assert_eq!(outcome.global_headers, pairs(&[("X-Failing", "1")]));
}

#[test]
fn global_headers_report_ignores_replaced_builtins() {
    let outcome = run_session(
        "client.global.headers.set(\"X-A\", \"1\");\n\
         Object.keys = () => [];\n\
         JSON.stringify = () => \"\\\"tampered\\\"\";\n\
         Array.prototype.push = function () {};",
        &[],
        &Globals::new(),
    );
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.global_headers, pairs(&[("X-A", "1")]));
}

#[test]
fn exit_stops_the_handler_without_failing_it() {
    let start = globals(&[("kept", json!("old"))]);
    let outcome = support::run_with(
        "client.test(\"registered\", function () {});\n\
         client.global.set(\"kept\", \"new\");\n\
         client.global.headers.set(\"X-Before-Exit\", \"1\");\n\
         client.exit();\n\
         client.log(\"unreachable\");",
        &support::echo_response(),
        &start,
    );
    assert_eq!(outcome.error, None);
    assert!(outcome.passed());
    assert!(outcome.tests.is_empty(), "{:?}", outcome.tests);
    assert!(outcome.logs.is_empty());
    assert_eq!(outcome.globals, start);
    assert_eq!(outcome.global_headers, pairs(&[("X-Before-Exit", "1")]));
}

#[test]
fn exit_can_be_caught() {
    let outcome = run("try { client.exit(); } catch (e) { client.log(\"caught \" + e.message); }");
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["caught Exit from script"]);
}

#[test]
fn exit_inside_a_test_fails_only_that_test() {
    let outcome = run(
        "client.test(\"exiting\", function () {\n  client.exit();\n});\n\
         client.test(\"next\", function () {});",
    );
    assert_eq!(outcome.error, None);
    assert_eq!(
        outcome.tests[0].failure,
        Some(CheckFailure {
            message: "Exit from script".to_owned(),
            line: Some(FIRST_LINE + 1),
        })
    );
    assert!(outcome.tests[1].passed());
}

#[test]
fn exit_after_an_await_stops_the_handler() {
    let outcome = run("await sleep(1);\nclient.exit();\nclient.log(\"unreachable\");");
    assert_eq!(outcome.error, None);
    assert!(outcome.logs.is_empty());
}

#[test]
fn request_environment_reads_the_selected_environment() {
    let environment = globals(&[("host", json!("localhost:8795")), ("port", json!(8795))]);
    let outcome = run_session(
        "client.log(request.environment.get(\"host\"));\n\
         client.log(request.environment.get(\"port\"));\n\
         client.log(request.environment.get(\"missing\"));",
        &[],
        &environment,
    );
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["localhost:8795", "8795", "null"]);
}
