//! Helpers shared by the `script_*` tests, included with `#[path]`.
#![allow(dead_code, clippy::must_use_candidate, clippy::missing_panics_doc)]

use std::path::Path;
use std::time::Duration;

use relay_core::Response;
use relay_core::script::{
    Globals, HandlerInput, HandlerOrigin, HandlerOutcome, Limits, run_response_handler,
};
use serde_json::{Value, json};

/// Line of the script's first character in the pretend `.http` file.
pub const FIRST_LINE: usize = 10;

pub fn response(status: u16, content_type: &str, body: &str) -> Response {
    Response {
        status,
        headers: vec![("content-type".to_owned(), content_type.to_owned())],
        body: body.as_bytes().to_vec(),
        timings: relay_core::Timings::default(),
        redirects: Vec::new(),
    }
}

pub fn echo_response() -> Response {
    let echo = json!({
        "method": "GET",
        "path": "/books",
        "query": { "limit": ["2"] },
        "headers": { "accept": ["application/json"] },
        "body": null,
        "items": [{ "id": "b-1" }, { "id": "b-2" }],
    });
    response(200, "application/json", &echo.to_string())
}

pub fn run(script: &str) -> HandlerOutcome {
    run_with(script, &echo_response(), &Globals::new())
}

pub fn run_with(script: &str, response: &Response, globals: &Globals) -> HandlerOutcome {
    run_limited(script, response, globals, Limits::default())
}

pub fn run_limited(
    script: &str,
    response: &Response,
    globals: &Globals,
    limits: Limits,
) -> HandlerOutcome {
    let input = HandlerInput {
        limits,
        ..input(response, globals, &[], &NO_ENVIRONMENT)
    };
    run_response_handler(script, &input)
}

static NO_ENVIRONMENT: Globals = Globals::new();

pub fn input<'a>(
    response: &'a Response,
    globals: &'a Globals,
    global_headers: &'a [(String, String)],
    environment: &'a Globals,
) -> HandlerInput<'a> {
    HandlerInput {
        response,
        method: "GET",
        url: "http://localhost:8787/books?limit=2",
        globals,
        global_headers,
        environment,
        variables: &NO_ENVIRONMENT,
        origin: HandlerOrigin {
            path: Path::new("test.http"),
            first_line: FIRST_LINE,
        },
        limits: Limits::default(),
    }
}

/// Runs `script` with global headers and environment values from earlier requests.
pub fn run_session(
    script: &str,
    global_headers: &[(String, String)],
    environment: &Globals,
) -> HandlerOutcome {
    let response = echo_response();
    let globals = Globals::new();
    run_response_handler(
        script,
        &input(&response, &globals, global_headers, environment),
    )
}

pub fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

pub fn short_limits() -> Limits {
    Limits {
        time: Duration::from_millis(300),
        ..Limits::default()
    }
}

/// Logs `expr` from the handler body and returns that single log line.
pub fn eval_logged(expr: &str, response: &Response) -> String {
    let outcome = run_with(&format!("client.log({expr});"), response, &Globals::new());
    assert_eq!(outcome.error, None, "{expr}");
    assert_eq!(outcome.logs.len(), 1, "{expr}: {:?}", outcome.logs);
    outcome.logs[0].clone()
}

pub fn globals(pairs: &[(&str, Value)]) -> Globals {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}
