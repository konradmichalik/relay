//! Pre-request handlers: `request.variables`, the request view, `crypto` and failures.
//! Expected digests were printed by `ijhttp` 2025.2 for the same calls.

use std::collections::BTreeMap;
use std::path::Path;

use relay_core::resolve::{HeaderView, RequestView};
use relay_core::script::{
    Globals, HandlerOrigin, HandlerOutcome, Limits, PreRequestInput, ScriptErrorKind,
    run_pre_request_handler,
};
use serde_json::json;

const FIRST_LINE: usize = 3;

fn view() -> RequestView {
    RequestView {
        method: "POST".to_owned(),
        url_raw: "http://{{host}}/sign?pv={{pv}}".to_owned(),
        url_substituted: "http://localhost:8787/sign?pv={{pv}}".to_owned(),
        headers: vec![HeaderView {
            name: "X-A".to_owned(),
            raw: "{{inplace}}".to_owned(),
            substituted: "IP".to_owned(),
        }],
        body_raw: Some("{\"a\": \"{{inplace}}\"}".to_owned()),
        body_substituted: Some("{\"a\": \"IP\"}".to_owned()),
        dynamic: BTreeMap::new(),
    }
}

fn run_full(
    script: &str,
    request: &RequestView,
    globals: &Globals,
    variables: &Globals,
) -> HandlerOutcome {
    let environment: Globals = [("secret".to_owned(), json!("key-123"))]
        .into_iter()
        .collect();
    let input = PreRequestInput {
        request,
        globals,
        global_headers: &[],
        environment: &environment,
        variables,
        origin: HandlerOrigin {
            path: Path::new("test.http"),
            first_line: FIRST_LINE,
        },
        limits: Limits::default(),
    };
    run_pre_request_handler(script, &input)
}

fn run(script: &str) -> HandlerOutcome {
    run_full(script, &view(), &Globals::new(), &Globals::new())
}

fn logged(script: &str) -> Vec<String> {
    let outcome = run(script);
    assert_eq!(outcome.error, None, "{script}");
    outcome.logs
}

#[test]
fn variables_are_set_and_read_back_with_their_type() {
    let outcome = run("
client.log(String(request.variables.get(\"pv\")));
request.variables.set(\"pv\", \"PV\");
request.variables.set(\"n\", 42);
request.variables.set(\"o\", { a: [1] });
client.log(request.variables.get(\"pv\"), request.variables.get(\"n\") + 1);");
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.logs, ["undefined", "PV 43"]);
    let expected: Globals = [
        ("n".to_owned(), json!(42)),
        ("o".to_owned(), json!({ "a": [1] })),
        ("pv".to_owned(), json!("PV")),
    ]
    .into_iter()
    .collect();
    assert_eq!(outcome.variables, expected);
}

#[test]
fn variables_of_an_earlier_handler_are_visible() {
    let earlier: Globals = [("a".to_owned(), json!("A"))].into_iter().collect();
    let outcome = run_full(
        "request.variables.set(\"b\", request.variables.get(\"a\") + \"B\");",
        &view(),
        &Globals::new(),
        &earlier,
    );
    assert_eq!(outcome.variables.get("b"), Some(&json!("AB")));
    assert_eq!(outcome.variables.get("a"), Some(&json!("A")));
}

#[test]
fn the_request_is_seen_raw_and_substituted() {
    let logs = logged(
        "
client.log(request.method);
client.log(request.url.getRaw());
client.log(request.url.tryGetSubstituted());
client.log(request.body.getRaw());
client.log(request.body.tryGetSubstituted());
const h = request.headers.all()[0];
client.log(h.name, h.getRawValue(), h.tryGetSubstitutedValue());
client.log(request.headers.findByName(\"x-a\").name, request.headers.findByName(\"nope\"));
client.log(request.environment.get(\"secret\"), request.environment.get(\"none\"));",
    );
    assert_eq!(
        logs,
        [
            "POST",
            "http://{{host}}/sign?pv={{pv}}",
            "http://localhost:8787/sign?pv={{pv}}",
            "{\"a\": \"{{inplace}}\"}",
            "{\"a\": \"IP\"}",
            "X-A {{inplace}} IP",
            "X-A null",
            "key-123 null",
        ]
    );
}

#[test]
fn a_request_without_body_has_null_bodies() {
    let request = RequestView {
        body_raw: None,
        body_substituted: None,
        ..view()
    };
    let outcome = run_full(
        "client.log(request.body.getRaw(), request.body.tryGetSubstituted());",
        &request,
        &Globals::new(),
        &Globals::new(),
    );
    assert_eq!(outcome.logs, ["null null"]);
}

#[test]
fn response_handler_members_do_not_exist_as_in_ijhttp() {
    let logs = logged(
        "client.log([typeof client.test, typeof client.assert, typeof client.exit, typeof response].join());",
    );
    assert_eq!(logs, ["undefined,undefined,undefined,undefined"]);
}

#[test]
fn globals_set_before_sending_reach_the_outcome() {
    let outcome = run("client.global.set(\"token\", \"t\");");
    assert_eq!(outcome.globals.get("token"), Some(&json!("t")));
}

#[test]
fn an_exception_fails_with_the_line_and_discards_globals_and_variables() {
    let before: Globals = [("kept".to_owned(), json!(1))].into_iter().collect();
    let outcome = run_full(
        "client.global.set(\"lost\", 1);\nrequest.variables.set(\"x\", 1);\nthrow new Error(\"boom\");",
        &view(),
        &before,
        &Globals::new(),
    );
    let error = outcome.error.expect("fails");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert_eq!(error.message, "Error: boom");
    assert_eq!(error.line, Some(FIRST_LINE + 2));
    assert_eq!(outcome.globals, before);
    assert!(outcome.variables.is_empty());
}

#[test]
fn calling_client_test_is_a_type_error() {
    let outcome = run("client.test(\"t\", function () {});");
    let error = outcome.error.expect("fails");
    assert_eq!(error.kind, ScriptErrorKind::Exception);
    assert!(error.message.starts_with("TypeError"), "{}", error.message);
}

#[test]
fn iteration_is_unsupported() {
    let outcome = run("request.iteration();");
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::UnsupportedApi)
    );
}

#[test]
fn digests_match_ijhttp() {
    let logs = logged(
        "
client.log(crypto.sha256().updateWithText(\"abc\").digest().toHex());
client.log(crypto.sha256().updateWithText(\"abc\").digest().toBase64());
client.log(crypto.sha256().updateWithText(\"abc\").digest().toBase64(true));
client.log(crypto.md5().updateWithText(\"abc\").digest().toHex());
client.log(crypto.sha1().updateWithText(\"abc\").digest().toHex());
client.log(crypto.sha384().updateWithText(\"abc\").digest().toHex());
client.log(crypto.sha512().updateWithText(\"abc\").digest().toHex());
client.log(crypto.sha256().updateWithHex(\"616263\").digest().toHex());
client.log(crypto.sha256().updateWithBase64(\"YWJj\").digest().toHex());
client.log(crypto.sha256().updateWithText(\"a\").updateWithText(\"bc\").digest().toHex());
client.log(crypto.sha256().updateWithText(\"\\u00e4\").digest().toHex());
client.log(crypto.sha256().updateWithText(\"\\u00e4\", \"ISO-8859-1\").digest().toHex());
client.log(crypto.sha1().updateWithBase64(\"-_8\", true).digest().toHex());
client.log(crypto.sha256().updateWithHex(\"ABCDEF\").digest().toHex());",
    );
    assert_eq!(
        logs,
        [
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=",
            "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0",
            "900150983cd24fb0d6963f7d28e17f72",
            "a9993e364706816aba3e25717850c26c9cd0d89d",
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "33e6d73fee82904c8d7afb78de1154d1e8dc2a0edb08120e63df5b9385c2d9cc",
            "5e1effe9b7bab73dce628ccd9f0cbbb16c1e6efc6c4f311e59992a467bc119fd",
            "4a2304d54de8a9d5e384b5764628862805c63ecc",
            "995da3cf545787d65f9ced52674e92ee8171c87c7a4008aa4349ec47d21609a7",
        ]
    );
}

#[test]
fn hmacs_match_ijhttp() {
    let logs = logged("
client.log(crypto.hmac.sha256().withTextSecret(\"key\").updateWithText(\"abc\").digest().toHex());
client.log(crypto.hmac.sha256().withHexSecret(\"6b6579\").updateWithText(\"abc\").digest().toHex());
client.log(crypto.hmac.sha256().withBase64Secret(\"a2V5\").updateWithText(\"abc\").digest().toHex());
client.log(crypto.hmac.md5().withTextSecret(\"key\").updateWithText(\"abc\").digest().toHex());
client.log(crypto.hmac.sha1().withTextSecret(\"key\").updateWithText(\"abc\").digest().toHex());
client.log(crypto.hmac.sha512().withTextSecret(\"key\").updateWithText(\"abc\").digest().toBase64());
client.log(crypto.hmac.sha384().withTextSecret(\"key\").updateWithText(\"abc\").digest().toHex());
client.log(crypto.hmac.sha256().withTextSecret(request.environment.get(\"secret\")).updateWithText(request.body.tryGetSubstituted()).digest().toHex() !== \"\");");
    assert_eq!(
        logs,
        [
            "9c196e32dc0175f86f4b1cb89289d6619de6bee699e4c378e68309ed97a1a6ab",
            "9c196e32dc0175f86f4b1cb89289d6619de6bee699e4c378e68309ed97a1a6ab",
            "9c196e32dc0175f86f4b1cb89289d6619de6bee699e4c378e68309ed97a1a6ab",
            "d2fe98063f876b03193afb49b4979591",
            "4fd0b215276ef12f2b3e4c8ecac2811498b656fc",
            "OSaiB8jEKwxBeSy9PhoaqvX3olcE9i38k5xJh9184GAAnFuxwkRzVbMhbxC1N+mvp7ZKTlORsNYxFy0Hk54Ieg==",
            "30ddb9c8f347cffbfb44e519d814f074cf4047a55d6f563324f1c6a33920e5edfb2a34bac60bdc96cd33a95623d7d638",
            "true",
        ]
    );
}

#[test]
fn a_second_digest_starts_empty_as_in_ijhttp() {
    let logs = logged(
        "
const d = crypto.sha256().updateWithText(\"abc\");
d.digest();
client.log(d.digest().toHex());",
    );
    assert_eq!(
        logs,
        ["e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"]
    );
}

#[test]
fn bad_crypto_input_throws_where_it_is_given() {
    let logs = logged(
        "
let caught = [];
try { crypto.sha256().updateWithHex(\"xyz\"); } catch (e) { caught.push(e instanceof Error); }
try { crypto.sha256().updateWithText(null); } catch (e) { caught.push(String(e)); }
client.log(caught.join(\"|\"));
client.log(typeof crypto.randomUUID(), crypto.randomUUID().length);",
    );
    assert_eq!(
        logs,
        [
            "true|Error: non-nullable value is null or undefined",
            "string 36",
        ]
    );
}

#[test]
fn crypto_subtle_is_unsupported() {
    let outcome = run("crypto.subtle.importKey();");
    assert_eq!(
        outcome.error.map(|e| e.kind),
        Some(ScriptErrorKind::UnsupportedApi)
    );
}
