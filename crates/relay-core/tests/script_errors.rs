#[path = "script_support/mod.rs"]
mod support;

use std::path::Path;
use std::time::{Duration, Instant};

use relay_core::script::{
    Globals, HandlerInput, HandlerOrigin, Limits, ScriptErrorKind, run_response_handler,
};
use serde_json::json;
use support::{FIRST_LINE, echo_response, globals, run, run_limited, run_with, short_limits};

#[test]
fn exception_reports_kind_message_and_http_line() {
    let input = globals(&[("keep", json!(1))]);
    let outcome = run_with(
        "
client.global.set(\"lost\", true);
client.test(\"never runs\", function () {});
null.boom;",
        &echo_response(),
        &input,
    );
    let error = outcome.error.expect("exception expected");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert_eq!(error.kind.code(), "script.exception");
    assert_eq!(
        error.message,
        "TypeError: cannot read property 'boom' of null"
    );
    assert_eq!(error.line, Some(FIRST_LINE + 3));
    assert!(outcome.tests.is_empty());
    assert_eq!(outcome.globals, input);
}

#[test]
fn thrown_non_errors_are_exceptions() {
    let outcome = run("\nthrow \"plain\";");
    let error = outcome.error.expect("exception expected");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert_eq!(error.message, "plain");
}

#[test]
fn syntax_error_points_to_its_line() {
    let outcome = run("client.log(1);\n\nvar = ;");
    let error = outcome.error.expect("syntax error expected");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert!(
        error.message.starts_with("SyntaxError"),
        "{}",
        error.message
    );
    assert_eq!(error.line, Some(FIRST_LINE + 2));
    assert!(outcome.logs.is_empty());
}

#[test]
fn rejected_await_is_an_exception() {
    let outcome = run("\nawait Promise.reject(new Error(\"nope\"));");
    let error = outcome.error.expect("rejection expected");
    assert_eq!(error.message, "Error: nope");
    assert_eq!(error.line, Some(FIRST_LINE + 1));
}

#[test]
fn handler_file_lines_start_at_one() {
    let response = echo_response();
    let input = HandlerInput {
        response: &response,
        method: "GET",
        url: "http://localhost/",
        globals: &Globals::new(),
        origin: HandlerOrigin {
            path: Path::new("handlers/check.js"),
            first_line: 1,
        },
        limits: Limits::default(),
    };
    let outcome = run_response_handler("client.log(1);\nundefinedName;", &input);
    let error = outcome.error.expect("reference error expected");
    assert_eq!(error.line, Some(2));
    assert!(
        error.message.starts_with("ReferenceError"),
        "{}",
        error.message
    );
}

#[test]
fn infinite_loop_times_out() {
    let started = Instant::now();
    let outcome = run_limited(
        "client.global.set(\"lost\", 1);\nwhile (true) {}",
        &echo_response(),
        &Globals::new(),
        short_limits(),
    );
    let error = outcome.error.expect("timeout expected");
    assert_eq!(error.kind, ScriptErrorKind::Timeout);
    assert_eq!(error.kind.code(), "script.timeout");
    assert!(error.message.contains("300 ms"), "{}", error.message);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(outcome.globals.is_empty());
}

#[test]
fn infinite_loop_cannot_be_caught() {
    let outcome = run_limited(
        "try { while (true) {} } catch (e) { client.log(\"caught\"); }",
        &echo_response(),
        &Globals::new(),
        short_limits(),
    );
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::Timeout)
    );
    assert!(outcome.logs.is_empty());
}

#[test]
fn infinite_loop_in_a_test_times_out() {
    let outcome = run_limited(
        "client.test(\"spins\", function () { for (;;) {} });",
        &echo_response(),
        &Globals::new(),
        short_limits(),
    );
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::Timeout)
    );
}

#[test]
fn sleep_beyond_the_limit_times_out_without_waiting() {
    let started = Instant::now();
    let outcome = run_limited(
        "await sleep(60000);",
        &echo_response(),
        &Globals::new(),
        short_limits(),
    );
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::Timeout)
    );
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn memory_limit_stops_runaway_allocation() {
    let limits = Limits {
        memory_bytes: 8 * 1024 * 1024,
        ..Limits::default()
    };
    let outcome = run_limited(
        "var a = []; for (;;) { a.push(\"x\".repeat(1024) + a.length); }",
        &echo_response(),
        &Globals::new(),
        limits,
    );
    let error = outcome.error.expect("allocation must fail");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert!(error.message.contains("out of memory"), "{}", error.message);
}

const UNSUPPORTED: &[(&str, &str)] = &[
    ("client.exit()", "client.exit"),
    ("client.variables.global.get(\"a\")", "client.variables"),
    (
        "client.global.headers.set(\"a\", \"b\")",
        "client.global.headers",
    ),
    ("response.cookies()", "response.cookies"),
    ("response.cookiesByName(\"a\")", "response.cookiesByName"),
    ("request.url()", "request.url"),
    ("request.body()", "request.body"),
    ("request.headers.all()", "request.headers"),
    ("request.variables.get(\"a\")", "request.variables"),
    ("request.environment.get(\"a\")", "request.environment"),
    ("request.iteration()", "request.iteration"),
    ("request.templateValue(0)", "request.templateValue"),
    ("crypto.sha256()", "crypto"),
];

#[test]
fn unsupported_members_raise_unsupported_api() {
    for (code, member) in UNSUPPORTED {
        let outcome = run(&format!("\n{code};"));
        let error = outcome
            .error
            .unwrap_or_else(|| panic!("{code} passed silently"));
        assert_eq!(error.kind, ScriptErrorKind::UnsupportedApi, "{code}");
        assert_eq!(error.kind.code(), "script.unsupported_api");
        assert!(error.message.contains(member), "{code}: {}", error.message);
        assert_eq!(error.line, Some(FIRST_LINE + 1), "{code}");
    }
}

#[test]
fn unsupported_member_cannot_be_swallowed_by_catch() {
    let outcome = run("try { client.exit(); } catch (e) { client.log(\"caught\"); }");
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::UnsupportedApi)
    );
}

#[test]
fn unsupported_member_inside_a_test_fails_test_and_handler() {
    let outcome = run("client.test(\"cookies\", function () {\n  response.cookies();\n});");
    let failure = outcome.tests[0].failure.as_ref().expect("test must fail");
    assert!(
        failure.message.contains("response.cookies"),
        "{}",
        failure.message
    );
    assert!(!outcome.passed());
    let error = outcome.error.expect("unsupported API must be reported");
    assert_eq!(error.kind, ScriptErrorKind::UnsupportedApi);
    assert_eq!(error.line, Some(FIRST_LINE + 1));
}

#[test]
fn every_handler_gets_a_fresh_context() {
    let first = run("globalThis.leak = 1; client.log(String(typeof leak));");
    let second = run("client.log(String(typeof leak));");
    assert_eq!(first.logs, ["number"]);
    assert_eq!(second.logs, ["undefined"]);
}
