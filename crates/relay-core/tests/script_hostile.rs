//! Handlers that try to break the host: replaced builtins and absurd timer delays.

#[path = "script_support/mod.rs"]
mod support;

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use relay_core::script::{Globals, HandlerOutcome};
use serde_json::json;
use support::{echo_response, globals, run_limited, short_limits};

/// Generous upper bound: the limit is 300 ms, a hang would never return.
const QUICK: Duration = Duration::from_secs(5);

/// Runs the handler on its own thread so a hang fails the test instead of blocking it.
fn run_quickly(script: &str) -> HandlerOutcome {
    let (sender, receiver) = mpsc::channel();
    let owned = script.to_owned();
    thread::spawn(move || {
        let outcome = run_limited(&owned, &echo_response(), &Globals::new(), short_limits());
        let _ = sender.send(outcome);
    });
    match receiver.recv_timeout(QUICK) {
        Ok(outcome) => outcome,
        Err(RecvTimeoutError::Timeout) => panic!("{script} did not finish within {QUICK:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{script} panicked"),
    }
}

fn assert_script_error_or_clean(outcome: &HandlerOutcome) {
    if let Some(error) = &outcome.error {
        assert!(error.kind.code().starts_with("script."), "{error:?}");
    }
}

#[test]
fn replaced_json_stringify_cannot_hang_the_report() {
    let outcome = run_quickly("JSON.stringify = function () { for (;;) {} };");
    assert_script_error_or_clean(&outcome);
}

#[test]
fn replaced_object_from_entries_cannot_hang_the_report() {
    let outcome = run_quickly("Object.fromEntries = function () { for (;;) {} };");
    assert_script_error_or_clean(&outcome);
}

#[test]
fn to_json_on_object_prototype_cannot_hang_the_report() {
    let outcome = run_quickly("Object.prototype.toJSON = () => { while (true) {} };");
    assert_script_error_or_clean(&outcome);
}

#[test]
fn to_json_on_array_prototype_cannot_hang_the_report() {
    let outcome = run_quickly("Array.prototype.toJSON = () => { while (true) {} };");
    assert_script_error_or_clean(&outcome);
}

#[test]
fn to_json_on_primitive_prototypes_cannot_hang_the_report() {
    let outcome = run_quickly(
        "client.global.set(\"s\", \"x\");
client.log(\"line\");
client.test(\"t\", () => { client.assert(false, \"no\"); });
for (const type of [String, Number, Boolean]) {
  type.prototype.toJSON = () => { while (true) {} };
}",
    );
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["line"]);
    assert_eq!(outcome.globals, globals(&[("s", json!("x"))]));
}

#[test]
fn report_has_its_own_deadline() {
    let outcome = run_quickly(
        "Array.prototype.join = function () { return { get trap() { for (;;) {} } }; };
client.log(1);",
    );
    let error = outcome.error.expect("timeout expected");
    assert_eq!(error.kind.code(), "script.timeout");
}

#[test]
fn globals_survive_replaced_builtins() {
    let outcome = run_quickly(
        "client.global.set(\"token\", { id: 1, tags: [\"a\"] });
client.log(\"hello\");
client.test(\"t\", () => {});
JSON.stringify = () => \"{}\";
JSON.parse = () => ({});
Object.fromEntries = () => ({});
Object.prototype.toJSON = () => 1;
Array.prototype.toJSON = () => 2;",
    );
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["hello"]);
    assert_eq!(outcome.tests.len(), 1);
    assert_eq!(
        outcome.globals,
        globals(&[("token", json!({ "id": 1, "tags": ["a"] }))])
    );
}

#[test]
fn absurd_timer_delays_do_not_panic() {
    for delay in [
        "Infinity",
        "1e308",
        "Number.MAX_VALUE",
        "NaN",
        "-1",
        "-Infinity",
    ] {
        let outcome = run_quickly(&format!("setTimeout(() => {{}}, {delay});"));
        assert_script_error_or_clean(&outcome);
    }
}

#[test]
fn infinite_sleep_times_out() {
    let outcome = run_quickly("await sleep(Infinity);");
    let error = outcome.error.expect("timeout expected");
    assert_eq!(error.kind.code(), "script.timeout");
}
