//! Output modes (M1-04), diagnostics (M1-06), `-L` and response redirects in `relay run`.

#[path = "support/mod.rs"]
mod support;

use support::{Workspace, stdout};

const PASSING: &str = "### Ping\nGET {{host}}/ping\n\n> {%\n  client.test(\"ok\", () => client.assert(response.status === 200, \"status\"));\n%}\n";
const MISSING: &str = "### Broken\nGET {{host}}/x?q={{nope}}\n";

#[test]
fn piped_output_has_no_escape_codes() {
    let ws = Workspace::new(PASSING);

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(0));
    assert!(!stdout(&out).contains('\x1b'), "{}", stdout(&out));
}

#[test]
fn color_always_paints_glyphs_by_meaning_and_keeps_them() {
    let ws = Workspace::new(PASSING);

    let out = ws.relay(&["run", "api.http", "--env", "local", "--color", "always"]);

    let text = stdout(&out);
    assert!(text.contains("\x1b[32m✓\x1b[0m"), "{text}");
    assert!(text.contains("\x1b[2m"), "timings are dim: {text}");
}

#[test]
fn color_always_wins_over_no_color_and_never_over_nothing() {
    let ws = Workspace::new(PASSING);

    let forced = ws
        .command(&["run", "api.http", "--env", "local", "--color", "always"])
        .env("NO_COLOR", "1")
        .output()
        .expect("relay runs");
    let never = ws.relay(&["run", "api.http", "--env", "local", "--color", "never"]);

    assert!(stdout(&forced).contains('\x1b'));
    assert!(!stdout(&never).contains('\x1b'));
}

#[test]
fn plain_errors_stay_on_two_lines() {
    let ws = Workspace::new(MISSING);

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        text.contains("      resolve.missing_variable: line 2: "),
        "{text}"
    );
    assert!(text.contains("        at api.http:2\n"), "{text}");
}

#[test]
fn rich_errors_show_the_source_line_with_a_pointer() {
    let ws = Workspace::new(MISSING);

    let out = ws.relay(&["run", "api.http", "--env", "local", "--color", "always"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(3));
    assert!(text.contains("api.http:2:"), "{text}");
    assert!(text.contains("GET {{host}}/x?q={{nope}}"), "{text}");
    assert!(text.contains("resolve.missing_variable"), "{text}");
}

#[test]
fn check_keeps_one_line_per_diagnostic_when_plain() {
    let ws = Workspace::new(MISSING);

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert!(
        text.starts_with("api.http:2 error resolve.missing_variable "),
        "{text}"
    );
}

#[test]
fn check_draws_snippets_in_rich_mode() {
    let ws = Workspace::new(MISSING);

    let out = ws.relay(&["check", "api.http", "--env", "local", "--color", "always"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(3));
    assert!(text.contains("api.http:2:"), "{text}");
    assert!(text.contains("GET {{host}}/x?q={{nope}}"), "{text}");
}

const POST: &str = "### Post\nPOST {{host}}/echo\nX-Token: {{token}}\nContent-Type: text/plain\n\nhello {{token}}\n";

fn logged(level: &str) -> String {
    let ws = Workspace::new(POST);
    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "-P",
        "token=TOPSECRET",
        "-L",
        level,
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    stdout(&out)
}

#[test]
fn basic_log_shows_request_and_status_above_the_result() {
    let text = logged("BASIC");

    let request = text.find("  > POST ").expect("request line");
    let status = text.find("  < 200 ").expect("status line");
    let row = text.find("  ✓ POST").expect("result row");
    assert!(request < status && status < row, "{text}");
    assert!(!text.contains("X-Token"), "{text}");
}

#[test]
fn headers_log_masks_secrets_and_leaves_out_bodies() {
    let text = logged("headers");

    assert!(text.contains("  > X-Token: ***\n"), "{text}");
    assert!(text.contains("  < content-type: "), "{text}");
    assert!(!text.contains("hello"), "{text}");
    assert!(!text.contains("TOPSECRET"), "{text}");
}

#[test]
fn verbose_log_adds_bodies() {
    let text = logged("VERBOSE");

    assert!(text.contains("  > hello ***\n"), "{text}");
    assert!(text.contains("  < {"), "{text}");
    assert!(!text.contains("TOPSECRET"), "{text}");
}

#[test]
fn show_secrets_unmasks_the_log() {
    let ws = Workspace::new(POST);

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "-P",
        "token=TOPSECRET",
        "-L",
        "HEADERS",
        "--show-secrets",
    ]);

    assert!(stdout(&out).contains("  > X-Token: TOPSECRET\n"));
}

const LOGGING: &str = "### Logs\n< {%\n  client.log(\"signing \" + request.environment.get(\"key\"));\n%}\nGET {{host}}/logs\n\n> {%\n  console.log(\"got\", response.status, { a: 1 });\n%}\n\n### Stopped\n< {%\n  client.log(\"first\\nsecond\");\n  throw new Error(\"boom\");\n%}\nGET {{host}}/stopped\n";

#[test]
fn handler_logs_show_with_the_exchange_log_only() {
    let ws = Workspace::new(LOGGING);
    std::fs::write(
        ws.path().join("http-client.private.env.json"),
        r#"{"local": {"key": "PRIVATEKEY"}}"#,
    )
    .expect("private env");

    let quiet = stdout(&ws.relay(&["run", "api.http", "--env", "local"]));
    let text = stdout(&ws.relay(&["run", "api.http", "--env", "local", "-L", "BASIC"]));

    assert!(!quiet.contains("signing"), "{quiet}");
    let pre = text.find("  | signing ***\n").expect("pre-request log");
    let request = text.find("  > GET ").expect("request line");
    let status = text.find("  < 200 ").expect("status line");
    let response = text.find("  | got 200 {\"a\":1}\n").expect("response log");
    assert!(pre < request && status < response, "{text}");
    assert!(text.contains("  | first\n  | second\n"), "{text}");
    assert!(!text.contains("PRIVATEKEY"), "{text}");
}

#[test]
fn response_redirect_writes_the_body_next_to_the_file() {
    let ws = Workspace::new("GET {{host}}/echo?n=7\n\n>> out/body.json\n");

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let body = std::fs::read_to_string(ws.path().join("out/body.json")).expect("written");
    assert!(body.contains("\"n\":[\"7\"]"), "{body}");
}

#[test]
fn response_redirect_outside_the_workspace_exits_three() {
    let ws = Workspace::new("GET {{host}}/echo\n\n>> ../escaped.json\n");

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3));
    assert!(stdout(&out).contains("resolve.path_outside_workspace"));
    assert!(!ws.path().join("../escaped.json").exists());
}
