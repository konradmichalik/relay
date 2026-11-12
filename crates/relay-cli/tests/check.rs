use std::path::Path;
use std::process::{Command, Output};

/// No echo server: `check` must not touch the network, so the host is unreachable on purpose.
struct Workspace {
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new(http: &str) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join(".git")).expect("git marker");
        std::fs::write(dir.path().join("api.http"), http).expect("http");
        std::fs::write(
            dir.path().join("http-client.env.json"),
            r#"{"local": {"host": "http://127.0.0.1:1"}}"#,
        )
        .expect("env");
        Self { dir }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn relay(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_relay"))
            .current_dir(self.path())
            .args(args)
            .output()
            .expect("relay runs")
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn valid_files_pass() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n");

    let out = ws.relay(&["check", ".", "--env", "local"]);

    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("1 request, 0 errors, 0 warnings"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn missing_variables_are_errors_with_location() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n\n### Other\nGET {{host}}/{{nope}}\n");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3));
    let text = stdout(&out);
    assert!(
        text.contains("api.http:5 error resolve.missing_variable"),
        "{text}"
    );
    assert!(text.contains("1 error"), "{text}");
}

#[test]
fn parse_errors_fail_the_check() {
    let ws = Workspace::new("GET {{host}}/x\nNotAHeader\n\n{}\n");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("api.http:2 error parse."),
        "{}",
        stdout(&out)
    );
}

#[test]
fn globals_set_by_an_earlier_handler_are_only_warnings() {
    let ws = Workspace::new(
        "### Login\nPOST {{host}}/login\n\n> {%\n  client.global.set(\"token\", response.body.token);\n%}\n\n### Me\nGET {{host}}/me\nAuthorization: Bearer {{token}}\n",
    );

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let text = stdout(&out);
    assert!(
        text.contains("api.http:10 warning resolve.missing_variable"),
        "{text}"
    );
}

#[test]
fn variables_a_pre_request_handler_sets_are_only_warnings() {
    let ws = Workspace::new(
        "### Signed\n< {%\n  request.variables.set(\"sig\", \"s\");\n  client.global.set(\"tok\", \"t\");\n%}\nGET {{host}}/a?sig={{sig}}&tok={{tok}}\n\n### Later\nGET {{host}}/b?tok={{tok}}&sig={{sig}}\n",
    );

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3), "{}", stdout(&out));
    let text = stdout(&out);
    assert!(
        text.contains("api.http:6 warning resolve.missing_variable"),
        "{text}"
    );
    assert!(
        text.contains("a pre-request handler of this request sets it at run time"),
        "{text}"
    );
    assert!(text.contains("2 requests, 1 error, 3 warnings"), "{text}");
}

#[test]
fn globals_used_before_they_are_set_stay_errors() {
    let ws = Workspace::new(
        "### Me\nGET {{host}}/me?t={{token}}\n\n### Login\nPOST {{host}}/login\n\n> {%\n  client.global.set('token', 'x');\n%}\n",
    );

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3), "{}", stdout(&out));
}

#[test]
fn missing_handler_files_are_errors() {
    let ws = Workspace::new("GET {{host}}/x\n\n> ./missing.js\n");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("resolve.missing_file"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn unknown_environment_is_a_usage_error() {
    let ws = Workspace::new("GET {{host}}/x\n");

    let out = ws.relay(&["check", "api.http", "--env", "nope"]);

    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn oauth_tokens_are_warnings_because_check_does_not_fetch_them() {
    let ws = Workspace::new(
        "GET http://127.0.0.1:1/a\nAuthorization: Bearer {{$auth.token(\"api\")}}\n",
    );
    std::fs::write(
        ws.path().join("http-client.env.json"),
        r#"{"local": {"Security": {"Auth": {"api": {"Type": "Mock", "Token": "t-mock"}}}}}"#,
    )
    .expect("env");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("warning resolve.auth_failed"), "{text}");
    assert!(text.contains("check does not fetch OAuth tokens"), "{text}");
}

#[test]
fn dialect_hints_are_printed_and_keep_exit_code_zero() {
    let ws =
        Workspace::new("# @note\nDELETE {{host}}/a\n\n###\nGET {{host}}/b\n\n?? status == 200\n");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.contains("api.http: looks like VS Code REST Client and httpYac (lines 1, 7)"),
        "{text}"
    );
    assert!(
        text.contains("api.http:1 hint dialect.rest_client.note"),
        "{text}"
    );
    assert!(
        text.contains("api.http:7 warning dialect.httpyac.assertion"),
        "{text}"
    );
    assert!(
        text.contains("2 requests, 0 errors, 1 warning, 1 hint"),
        "{text}"
    );
}

#[test]
fn jetbrains_files_get_no_dialect_line() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert!(!stdout(&out).contains("looks like"), "{}", stdout(&out));
}

#[test]
fn hints_render_as_snippets_in_rich_style() {
    let ws = Workspace::new("GET {{host}}/{{$guid}}\n");

    let out = ws.relay(&["--color", "always", "check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert!(text.contains("dialect.rest_client.guid"), "{text}");
    assert!(text.contains("{{$uuid}}"), "{text}");
}

#[test]
fn a_hint_on_an_error_line_is_the_help_of_that_error() {
    let ws = Workspace::new("GET {{host}}/{{$guid}}\n");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert!(
        text.contains("api.http:1 error resolve.unsupported_variable"),
        "{text}"
    );
    assert!(
        text.contains(
            "\n  help dialect.rest_client.guid: `{{$guid}}` is VS Code REST Client syntax"
        ),
        "{text}"
    );
    assert!(!text.contains("hint dialect.rest_client.guid"), "{text}");
    assert!(text.contains("1 request, 1 error, 0 warnings\n"), "{text}");
}

#[test]
fn rich_errors_carry_the_hint_as_help() {
    let ws = Workspace::new("GET {{host}}/{{$guid}}\n");

    let out = ws.relay(&["--color", "always", "check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert!(text.contains("resolve.unsupported_variable"), "{text}");
    assert!(text.contains("help:"), "{text}");
    assert_eq!(
        text.matches("dialect.rest_client.guid").count(),
        1,
        "{text}"
    );
}

const SECRET: &str = "synthetic-secret-4711";

#[test]
fn rest_client_settings_get_a_note_without_their_values() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n");
    std::fs::create_dir(ws.path().join(".vscode")).expect("dir");
    std::fs::write(
        ws.path().join(".vscode/settings.json"),
        format!(
            "{{\n  // comment\n  \"rest-client.environmentVariables\": {{\"local\": {{\"token\": \"{SECRET}\"}}}},\n}}\n"
        ),
    )
    .expect("settings");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    let note = text
        .lines()
        .find(|line| line.contains("note dialect.rest_client.env_file"))
        .unwrap_or_else(|| panic!("no note in {text}"));
    assert!(note.starts_with(".vscode/settings.json: "), "{note}");
    assert!(note.contains("http-client.env.json"), "{note}");
    assert!(note.contains("http-client.private.env.json"), "{note}");
    assert!(!text.contains(SECRET), "{text}");
    assert!(!text.contains("token"), "{text}");
}

#[test]
fn settings_without_rest_client_environments_get_no_note() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n");
    std::fs::create_dir(ws.path().join(".vscode")).expect("dir");
    std::fs::write(
        ws.path().join(".vscode/settings.json"),
        "{\"editor.tabSize\": 2}\n",
    )
    .expect("settings");

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    assert!(!stdout(&out).contains(" note "), "{}", stdout(&out));
}

#[test]
fn httpyac_configs_get_a_note_each() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n");
    for name in ["httpyac.config.js", ".httpyac.json", ".httpyac.js"] {
        std::fs::write(
            ws.path().join(name),
            format!("module.exports = {{ token: '{SECRET}' }};\n"),
        )
        .expect("config");
    }

    let out = ws.relay(&["check", "api.http", "--env", "local"]);

    let text = stdout(&out);
    for name in ["httpyac.config.js", ".httpyac.json", ".httpyac.js"] {
        let note = format!("{name}: note dialect.httpyac.env_file");
        assert!(
            text.lines().any(|line| line.starts_with(&note)),
            "{name}: {text}"
        );
    }
    assert!(!text.contains(SECRET), "{text}");
}

#[test]
fn a_dotenv_file_gets_a_note_only_when_a_request_reads_it() {
    let ws = Workspace::new("### Ping\nGET {{host}}/ping\n");
    std::fs::write(ws.path().join(".env"), format!("TOKEN={SECRET}\n")).expect("dotenv");

    let plain = ws.relay(&["check", "api.http", "--env", "local"]);
    std::fs::write(
        ws.path().join("api.http"),
        "### Ping\nGET {{host}}/ping?k={{$dotenv TOKEN}}\n",
    )
    .expect("http");
    let reading = ws.relay(&["check", "api.http", "--env", "local"]);

    assert!(!stdout(&plain).contains(".env:"), "{}", stdout(&plain));
    let text = stdout(&reading);
    assert!(
        text.lines()
            .any(|line| line.starts_with(".env: note dialect.rest_client.dotenv_file")),
        "{text}"
    );
    assert!(!text.contains(SECRET), "{text}");
}
