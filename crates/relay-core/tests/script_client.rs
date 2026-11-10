#[path = "script_support/mod.rs"]
mod support;

use relay_core::script::{CheckFailure, Globals, HandlerOutcome, ScriptErrorKind};
use serde_json::json;
use support::{FIRST_LINE, echo_response, globals, run, run_with};

#[test]
fn passing_and_failing_tests_are_reported_by_name() {
    let outcome = run("
client.test(\"passes\", function () { client.assert(true, \"fine\"); });
client.test(\"fails\", function () {
    client.assert(1 === 2, \"one is not two\");
});");
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.tests.len(), 2);
    assert_eq!(outcome.tests[0].name, "passes");
    assert!(outcome.tests[0].passed());
    assert_eq!(outcome.tests[1].name, "fails");
    assert_eq!(
        outcome.tests[1].failure,
        Some(CheckFailure {
            message: "one is not two".to_owned(),
            line: Some(FIRST_LINE + 3),
        })
    );
    assert!(!outcome.passed());
}

#[test]
fn tests_run_after_the_handler_body() {
    let outcome = run("
var seq = [];
client.test(\"first\", function () { seq.push(\"t\"); });
seq.push(\"h\");
client.test(\"report\", function () { client.log(seq.join(\",\")); });");
    assert_eq!(outcome.logs, ["h,t"]);
}

#[test]
fn failing_assert_ends_only_its_test() {
    let outcome = run("
client.test(\"t1\", function () {
    client.assert(false, \"first\");
    client.log(\"unreachable\");
    client.assert(false, \"second\");
});
client.test(\"t2\", function () { client.assert(\"yes\", \"truthy string\"); });");
    assert!(outcome.logs.is_empty());
    let first = outcome.tests[0]
        .failure
        .as_ref()
        .map(|f| f.message.as_str());
    assert_eq!(first, Some("first"));
    assert!(outcome.tests[1].passed());
    assert_eq!(outcome.error, None);
}

#[test]
fn assert_without_message_and_falsy_values() {
    let outcome = run("
client.test(\"zero\", function () { client.assert(0); });
client.test(\"empty\", function () { client.assert(\"\", \"empty string\"); });");
    let messages: Vec<_> = outcome
        .tests
        .iter()
        .filter_map(|t| t.failure.as_ref().map(|f| f.message.clone()))
        .collect();
    assert_eq!(messages, ["Assert failed", "empty string"]);
}

#[test]
fn assert_outside_a_test_stops_the_handler_and_discards_globals() {
    let input = globals(&[("kept", json!("before"))]);
    let outcome = run_with(
        "client.global.set(\"lost\", 1);
client.test(\"never\", function () {});
client.assert(false, \"outside\");
client.log(\"unreachable\");",
        &echo_response(),
        &input,
    );
    assert_eq!(
        outcome.assertion_failures,
        [CheckFailure {
            message: "outside".to_owned(),
            line: Some(FIRST_LINE + 2),
        }]
    );
    assert!(outcome.tests.is_empty());
    assert!(outcome.logs.is_empty());
    assert_eq!(outcome.globals, input);
    assert_eq!(outcome.error, None);
    assert!(!outcome.passed());
}

#[test]
fn passing_assert_outside_a_test_is_silent() {
    let outcome = run("client.assert(true, \"ok\");");
    assert!(outcome.passed());
    assert!(outcome.assertion_failures.is_empty());
}

#[test]
fn client_log_and_console_log_collect_lines() {
    let outcome = run("
client.log(\"plain\");
client.log(42);
console.log(\"a\", 1, { b: [true, null] });");
    assert_eq!(outcome.logs, ["plain", "42", "a 1 {\"b\":[true,null]}"]);
}

#[test]
fn global_set_keeps_types_and_reaches_the_outcome() {
    let outcome = run("
client.global.set(\"token\", \"abc\");
client.global.set(\"count\", 3);
client.global.set(\"nested\", { a: [1, 2] });
client.test(\"in test\", function () { client.global.set(\"fromTest\", true); });");
    let expected = globals(&[
        ("count", json!(3)),
        ("fromTest", json!(true)),
        ("nested", json!({ "a": [1, 2] })),
        ("token", json!("abc")),
    ]);
    assert_eq!(outcome.globals, expected);
}

#[test]
fn global_get_reads_input_and_own_values() {
    let input = globals(&[("sessionId", json!("s-9")), ("n", json!(7))]);
    let outcome = run_with(
        "
client.global.set(\"own\", \"x\");
client.log(client.global.get(\"sessionId\"));
client.log(typeof client.global.get(\"n\"));
client.log(client.global.get(\"own\"));
client.log(String(client.global.get(\"missing\")));",
        &echo_response(),
        &input,
    );
    assert_eq!(outcome.logs, ["s-9", "number", "x", "undefined"]);
    assert_eq!(outcome.globals.get("sessionId"), Some(&json!("s-9")));
}

#[test]
fn global_is_empty_clear_and_clear_all() {
    let input = globals(&[("a", json!(1)), ("b", json!(2))]);
    let outcome = run_with(
        "
client.log(String(client.global.isEmpty()));
client.global.clear(\"a\");
client.log(String(client.global.get(\"a\")));
client.global.clearAll();
client.log(String(client.global.isEmpty()));
client.global.set(\"c\", 3);",
        &echo_response(),
        &input,
    );
    assert_eq!(outcome.logs, ["false", "undefined", "true"]);
    assert_eq!(outcome.globals, globals(&[("c", json!(3))]));
}

#[test]
fn empty_handler_passes_and_keeps_globals() {
    let input = globals(&[("a", json!("x"))]);
    let outcome = run_with("", &echo_response(), &input);
    let expected = HandlerOutcome {
        globals: input.clone(),
        ..HandlerOutcome::default()
    };
    assert_eq!(outcome, expected);
    assert!(outcome.passed());
}

#[test]
fn exception_inside_a_test_fails_that_test_only() {
    let outcome = run("
client.test(\"throws\", function () { null.x; });
client.test(\"after\", function () { client.global.set(\"ok\", 1); });");
    let failure = outcome.tests[0]
        .failure
        .as_ref()
        .map(|f| (f.message.as_str(), f.line));
    assert_eq!(
        failure,
        Some((
            "TypeError: cannot read property 'x' of null",
            Some(FIRST_LINE + 1)
        ))
    );
    assert!(outcome.tests[1].passed());
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.globals, globals(&[("ok", json!(1))]));
}

#[test]
fn non_function_test_body_fails_the_test() {
    let outcome = run("client.test(\"bad\", \"not a function\");");
    assert!(!outcome.tests[0].passed());
    assert_eq!(outcome.error.map(|e| e.kind), None::<ScriptErrorKind>);
    assert_eq!(outcome.globals, Globals::new());
}
