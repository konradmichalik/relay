//! Drives one handler: fresh runtime, prelude, script, then a small event
//! loop that runs promise jobs and the prelude's timers until all settle.
//! Response and pre-request handlers share it; the prelude builds the API the
//! `phase` in the input asks for.

use std::thread;
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{Context, Ctx, Function, Object, Persistent, Promise, Runtime, Value};

use super::outcome::{Report, into_outcome, memory_outcome, timeout_outcome};
use super::{
    Globals, HandlerInput, HandlerOutcome, Limits, PreRequestInput, ScriptError, ScriptErrorKind,
    crypto,
};

const PRELUDE: &str = include_str!("prelude.js");
const PRELUDE_FILE: &str = "relay-prelude.js";
const XML_DOM: &str = include_str!("xml.js");
const XML_DOM_FILE: &str = "relay-xml.js";
/// The prelude finds user frames in stack traces by this name.
const HANDLER_FILE: &str = "relay-handler.js";
const REPORT_HEADROOM: usize = 4 * 1024 * 1024;
const OUT_OF_MEMORY_MARGIN: usize = 256 * 1024;

/// What one script run needs, whatever kind of handler it is.
pub(super) struct Job<'a> {
    /// The prelude's `input` object.
    json: String,
    pub limits: Limits,
    pub first_line: usize,
    pub globals: &'a Globals,
    pub global_headers: &'a [(String, String)],
    /// `request.variables` before the script; empty for response handlers.
    pub variables: &'a Globals,
}

/// Runs a response handler script and reports what it did. Never panics on
/// script problems; they end up in [`HandlerOutcome::error`].
#[must_use]
pub fn run_response_handler(script: &str, input: &HandlerInput<'_>) -> HandlerOutcome {
    static NO_VARIABLES: Globals = Globals::new();
    let job = Job {
        json: response_json(input),
        limits: input.limits,
        first_line: input.origin.first_line,
        globals: input.globals,
        global_headers: input.global_headers,
        variables: &NO_VARIABLES,
    };
    run(script, &job)
}

/// Runs a pre-request handler script (`< {% %}`, `< file.js`). Its `request.variables` end up
/// in [`HandlerOutcome::variables`]; there are no tests or assertions. Never panics on script
/// problems; they end up in [`HandlerOutcome::error`].
#[must_use]
pub fn run_pre_request_handler(script: &str, input: &PreRequestInput<'_>) -> HandlerOutcome {
    let job = Job {
        json: pre_request_json(input),
        limits: input.limits,
        first_line: input.origin.first_line,
        globals: input.globals,
        global_headers: input.global_headers,
        variables: input.variables,
    };
    run(script, &job)
}

fn run(script: &str, job: &Job<'_>) -> HandlerOutcome {
    execute(script, job).unwrap_or_else(|message| internal_failure(job, message))
}

fn execute(script: &str, input: &Job<'_>) -> Result<HandlerOutcome, String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    let started = Instant::now();
    let deadline = started + input.limits.time;
    runtime.set_memory_limit(input.limits.memory_bytes);
    interrupt_at(&runtime, deadline);
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    let handler = context.with(|ctx| {
        let host = install_prelude(&ctx, input, started)?;
        start_script(&ctx, &host, script)?;
        let finished = drive(&ctx, &host, started, deadline)?;
        Ok((Persistent::save(&ctx, host), finished))
    });
    let host = match handler {
        Ok((host, true)) => host,
        // Once the deadline passes every JS call is interrupted, whatever it was doing.
        Ok((_, false)) => return Ok(timeout_outcome(input)),
        Err(_) if Instant::now() >= deadline => return Ok(timeout_outcome(input)),
        Err(message) => return Err(message),
    };
    // QuickJS may throw `null` when even the error object does not fit, so
    // exhaustion is read from the heap rather than from the exception.
    let used = usize::try_from(runtime.memory_usage().malloc_size).unwrap_or(0);
    let out_of_memory = used + OUT_OF_MEMORY_MARGIN >= input.limits.memory_bytes;
    // A handler that ran out of memory still needs room to be reported.
    runtime.set_memory_limit(input.limits.memory_bytes + REPORT_HEADROOM);
    // The handler may have used up its own budget; reporting gets a fresh one.
    let report_deadline = Instant::now() + input.limits.time;
    interrupt_at(&runtime, report_deadline);
    let reported = context.with(|ctx| {
        let host = host.restore(&ctx).map_err(|e| e.to_string())?;
        call::<String>(&ctx, &host, "report", ())
    });
    let json = match reported {
        Ok(json) => json,
        Err(_) if Instant::now() >= report_deadline => return Ok(timeout_outcome(input)),
        Err(message) => return Err(message),
    };
    let outcome = into_outcome(Report::parse(&json)?, input);
    Ok(if out_of_memory {
        memory_outcome(outcome, input)
    } else {
        outcome
    })
}

fn interrupt_at(runtime: &Runtime, deadline: Instant) {
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
}

fn install_prelude<'js>(
    ctx: &Ctx<'js>,
    input: &Job<'_>,
    started: Instant,
) -> Result<Object<'js>, String> {
    let mut options = EvalOptions::default();
    options.filename = Some(PRELUDE_FILE.to_owned());
    let factory: Function = ctx
        .eval_with_options(PRELUDE, options)
        .map_err(|e| describe_caught(ctx, &e))?;
    let mut options = EvalOptions::default();
    options.filename = Some(XML_DOM_FILE.to_owned());
    let make_xml: Function = ctx
        .eval_with_options(XML_DOM, options)
        .map_err(|e| describe_caught(ctx, &e))?;
    let data = ctx
        .json_parse(input.json.as_str())
        .map_err(|e| describe_caught(ctx, &e))?;
    let now = Function::new(ctx.clone(), move || {
        started.elapsed().as_secs_f64() * 1000.0
    })
    .map_err(|e| e.to_string())?;
    factory
        .call((data, now, make_xml, crypto_host(ctx)?))
        .map_err(|e| describe_caught(ctx, &e))
}

/// `decode`, `digest` and `uuid` for the prelude's `crypto`. Results are `["ok", value…]` or
/// `["error", message]`, so the prelude throws in the handler's own frame.
fn crypto_host<'js>(ctx: &Ctx<'js>) -> Result<Object<'js>, String> {
    let host = Object::new(ctx.clone()).map_err(|e| e.to_string())?;
    let reply = |result: Result<Vec<String>, String>| match result {
        Ok(mut values) => {
            values.insert(0, "ok".to_owned());
            values
        }
        Err(message) => vec!["error".to_owned(), message],
    };
    let decode = Function::new(
        ctx.clone(),
        move |kind: String, value: String, option: String| {
            reply(crypto::decode(&kind, &value, &option).map(|hex| vec![hex]))
        },
    )
    .map_err(|e| e.to_string())?;
    let digest = Function::new(
        ctx.clone(),
        move |algorithm: String, key: Option<String>, data: String| {
            reply(crypto::digest(&algorithm, key.as_deref(), &data))
        },
    )
    .map_err(|e| e.to_string())?;
    let uuid = Function::new(ctx.clone(), || uuid::Uuid::new_v4().to_string())
        .map_err(|e| e.to_string())?;
    host.set("decode", decode).map_err(|e| e.to_string())?;
    host.set("digest", digest).map_err(|e| e.to_string())?;
    host.set("uuid", uuid).map_err(|e| e.to_string())?;
    Ok(host)
}

fn pre_request_json(input: &PreRequestInput<'_>) -> String {
    let request = input.request;
    let headers: Vec<[&str; 3]> = request
        .headers
        .iter()
        .map(|h| [h.name.as_str(), h.raw.as_str(), h.substituted.as_str()])
        .collect();
    serde_json::json!({
        "phase": "pre",
        "method": request.method,
        "url": [request.url_raw, request.url_substituted],
        "body": [request.body_raw, request.body_substituted],
        "requestHeaders": headers,
        "variables": input.variables,
        "globals": input.globals,
        "globalHeaders": input.global_headers,
        "environment": input.environment,
    })
    .to_string()
}

fn response_json(input: &HandlerInput<'_>) -> String {
    serde_json::json!({
        "phase": "response",
        "status": input.response.status,
        "headers": input.response.headers,
        "body": String::from_utf8_lossy(&input.response.body),
        "method": input.method,
        "requestVariables": input.variables,
        "globals": input.globals,
        "globalHeaders": input.global_headers,
        "environment": input.environment,
    })
    .to_string()
}

/// Top-level `await` is allowed, so the script always yields a promise; a
/// syntax error is the only failure reported synchronously.
fn start_script<'js>(ctx: &Ctx<'js>, host: &Object<'js>, script: &str) -> Result<(), String> {
    let mut options = EvalOptions::default();
    options.global = true;
    options.strict = false;
    options.promise = true;
    options.filename = Some(HANDLER_FILE.to_owned());
    match ctx.eval_with_options::<Promise, _>(script, options) {
        Ok(body) => call(ctx, host, "start", (body,)),
        Err(rquickjs::Error::Exception) => {
            let thrown = ctx.catch();
            call(ctx, host, "fail", (thrown,))
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Runs jobs and timers until nothing is left. Returns `false` on timeout.
fn drive<'js>(
    ctx: &Ctx<'js>,
    host: &Object<'js>,
    started: Instant,
    deadline: Instant,
) -> Result<bool, String> {
    loop {
        while ctx.execute_pending_job() {}
        if Instant::now() >= deadline {
            return Ok(false);
        }
        let next_due: f64 = call(ctx, host, "nextDue", ())?;
        if next_due < 0.0 {
            return Ok(true);
        }
        // Same clock origin as the prelude's `now`.
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        // Infinite or huge delays do not fit a `Duration`; they outlast any budget.
        let wait = Duration::try_from_secs_f64(((next_due - elapsed_ms) / 1000.0).max(0.0))
            .unwrap_or(Duration::MAX);
        let remaining = deadline.saturating_duration_since(Instant::now());
        if wait > remaining {
            thread::sleep(remaining);
            return Ok(false);
        }
        thread::sleep(wait);
        call::<()>(ctx, host, "fireDue", ())?;
    }
}

fn call<'js, R: rquickjs::FromJs<'js>>(
    ctx: &Ctx<'js>,
    host: &Object<'js>,
    name: &str,
    args: impl rquickjs::function::IntoArgs<'js>,
) -> Result<R, String> {
    host.get::<_, Function>(name)
        .and_then(|function| function.call(args))
        .map_err(|e| describe_caught(ctx, &e))
}

fn describe_caught(ctx: &Ctx<'_>, error: &rquickjs::Error) -> String {
    if !matches!(error, rquickjs::Error::Exception) {
        return error.to_string();
    }
    let thrown: Value = ctx.catch();
    thrown
        .as_exception()
        .map(ToString::to_string)
        .or_else(|| thrown.as_string().and_then(|s| s.to_string().ok()))
        .unwrap_or_else(|| "unknown exception".to_owned())
}

fn internal_failure(input: &Job<'_>, message: String) -> HandlerOutcome {
    HandlerOutcome {
        globals: input.globals.clone(),
        global_headers: input.global_headers.to_vec(),
        error: Some(ScriptError {
            kind: ScriptErrorKind::Exception,
            message,
            line: None,
        }),
        ..HandlerOutcome::default()
    }
}
