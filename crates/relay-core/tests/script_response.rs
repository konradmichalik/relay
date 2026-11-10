#[path = "script_support/mod.rs"]
mod support;

use std::time::Instant;

use relay_core::script::{Globals, ScriptErrorKind};
use support::{echo_response, eval_logged, response, run, run_with};

#[test]
fn json_body_is_parsed() {
    let echo = echo_response();
    assert_eq!(eval_logged("typeof response.body", &echo), "object");
    assert_eq!(eval_logged("response.body.query.limit[0]", &echo), "2");
    assert_eq!(eval_logged("response.body.items[1].id", &echo), "b-2");
}

#[test]
fn json_suffix_media_types_are_parsed() {
    let problem = response(
        400,
        "application/problem+json; charset=utf-8",
        "{\"title\":\"x\"}",
    );
    assert_eq!(eval_logged("response.body.title", &problem), "x");
}

#[test]
fn text_and_invalid_json_bodies_are_strings() {
    let text = response(200, "text/plain", "hello world");
    assert_eq!(eval_logged("typeof response.body", &text), "string");
    assert_eq!(eval_logged("response.body", &text), "hello world");
    let broken = response(200, "application/json", "{not json");
    assert_eq!(eval_logged("typeof response.body", &broken), "string");
    assert_eq!(eval_logged("response.body", &broken), "{not json");
}

#[test]
fn status_is_a_number() {
    let missing = response(404, "text/plain", "");
    assert_eq!(eval_logged("typeof response.status", &missing), "number");
    assert_eq!(eval_logged("response.status === 404", &missing), "true");
}

#[test]
fn headers_value_of_and_values_of() {
    let mut multi = echo_response();
    multi.headers.push(("x-a".to_owned(), "1".to_owned()));
    multi.headers.push(("x-a".to_owned(), "2".to_owned()));
    assert_eq!(
        eval_logged("response.headers.valueOf(\"X-A\")", &multi),
        "1"
    );
    assert_eq!(
        eval_logged("JSON.stringify(response.headers.valuesOf(\"x-a\"))", &multi),
        "[\"1\",\"2\"]"
    );
    assert_eq!(
        eval_logged("response.headers.valueOf(\"Content-Type\")", &multi),
        "application/json"
    );
    assert_eq!(
        eval_logged("String(response.headers.valueOf(\"x-none\"))", &multi),
        "null"
    );
    assert_eq!(
        eval_logged(
            "JSON.stringify(response.headers.valuesOf(\"x-none\"))",
            &multi
        ),
        "[]"
    );
}

#[test]
fn content_type_mime_type_and_charset() {
    let with_charset = response(200, "text/html; charset=ISO-8859-1", "<p/>");
    assert_eq!(
        eval_logged("response.contentType.mimeType", &with_charset),
        "text/html"
    );
    assert_eq!(
        eval_logged("response.contentType.charset", &with_charset),
        "ISO-8859-1"
    );
    let plain = response(200, "application/json", "{}");
    assert_eq!(
        eval_logged("JSON.stringify(response.contentType.charset)", &plain),
        "\"\""
    );
}

#[test]
fn json_path_simple_expressions() {
    let echo = echo_response();
    assert_eq!(
        eval_logged("jsonPath(response.body, \"$.path\")", &echo),
        "/books"
    );
    assert_eq!(
        eval_logged("jsonPath(response.body, \"$.items[1].id\")", &echo),
        "b-2"
    );
    assert_eq!(
        eval_logged("jsonPath(response.body, \"$['query']['limit'][0]\")", &echo),
        "2"
    );
    assert_eq!(
        eval_logged(
            "JSON.stringify(jsonPath(response.body, \"$.query\"))",
            &echo
        ),
        "{\"limit\":[\"2\"]}"
    );
}

#[test]
fn json_path_without_match_throws() {
    let outcome = run("jsonPath(response.body, \"$.nope\");");
    let error = outcome.error.expect("missing path must fail");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert!(
        error.message.contains("No results for path: $.nope"),
        "{}",
        error.message
    );
}

#[test]
fn json_path_unsupported_syntax_is_reported() {
    let outcome = run("jsonPath(response.body, \"$..id\");");
    let error = outcome.error.expect("deep scan is not implemented");
    assert_eq!(error.kind, ScriptErrorKind::UnsupportedApi);
    assert!(error.message.contains("$..id"), "{}", error.message);
}

#[test]
fn request_method_is_available() {
    assert_eq!(eval_logged("request.method", &echo_response()), "GET");
}

#[test]
fn sleep_waits_and_resumes_the_handler() {
    let started = Instant::now();
    let outcome = run("
var before = Date.now();
await sleep(60);
client.log(String(Date.now() - before >= 50));");
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["true"]);
    assert!(started.elapsed().as_millis() >= 50);
}

#[test]
fn set_timeout_runs_callbacks_in_order_and_clear_timeout_cancels() {
    let outcome = run("
setTimeout(function (x) { client.log(\"late \" + x); }, 30, \"arg\");
var id = setTimeout(function () { client.log(\"cancelled\"); }, 10);
setTimeout(function () { client.log(\"early\"); }, 5);
clearTimeout(id);");
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["early", "late arg"]);
}

#[test]
fn timers_finish_before_tests_and_can_set_globals() {
    let outcome = run_with(
        "
setTimeout(function () { client.global.set(\"t\", 1); }, 5);
await sleep(20);
client.test(\"sees timer\", function () { client.assert(client.global.get(\"t\") === 1, \"t\"); });",
        &echo_response(),
        &Globals::new(),
    );
    assert!(outcome.passed(), "{outcome:?}");
    assert_eq!(outcome.globals.get("t"), Some(&serde_json::json!(1)));
}
