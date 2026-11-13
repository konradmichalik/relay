use std::path::Path;
use std::process::{Command, Output};
use std::sync::OnceLock;

use serde_json::Value;

/// One echo server for all tests in this binary, on its own runtime thread.
fn echo_host() -> &'static str {
    static HOST: OnceLock<String> = OnceLock::new();
    HOST.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().expect("runtime");
            runtime.block_on(async {
                let addr = relay_echo_server::spawn(relay_echo_server::State::default())
                    .await
                    .expect("echo server");
                tx.send(addr).expect("send");
                std::future::pending::<()>().await;
            });
        });
        format!("http://{}", rx.recv().expect("echo address"))
    })
}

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
            format!(r#"{{"local": {{"host": "{}"}}}}"#, echo_host()),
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

const API: &str = "### Ping\n\
GET {{host}}/ping\n\
\n\
###\n\
POST {{host}}/books?limit=2\n\
Content-Type: application/json\n\
X-Custom: it's\n\
\n\
{\"title\": \"Dune\"}\n\
\n\
### Raw\n\
GET {{host}}/raw?__body=%7B%22a%22%3A1%7D\n\
\n\
### Dup\n\
GET {{host}}/dup/1\n\
\n\
### Dup\n\
GET {{host}}/dup/2\n";

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn echo(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("echo JSON: {e}\n{}", stdout(out)))
}

#[test]
fn sends_a_request_by_name_and_prints_status_headers_and_pretty_body() {
    let ws = Workspace::new(API);

    let out = ws.relay(&["send", "api.http#Ping", "--env", "local"]);

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with("HTTP/1.1 200\n"), "{text}");
    assert!(
        text.contains("\ncontent-type: application/json\n"),
        "{text}"
    );
    assert!(text.contains("\n\n{\n  \"method\": \"GET\""), "{text}");
    assert!(text.contains("\"path\": \"/ping\""), "{text}");
}

#[test]
fn sends_a_request_by_position_with_or_without_hash() {
    let ws = Workspace::new(API);

    for target in ["api.http#2", "api.http##2"] {
        let out = ws.relay(&["send", target, "--env", "local", "--raw"]);

        assert_eq!(out.status.code(), Some(0), "{target}: {}", stderr(&out));
        assert_eq!(echo(&out)["method"], "POST", "{target}");
    }
}

#[test]
fn sends_the_request_whose_block_contains_the_line() {
    let ws = Workspace::new(API);

    let out = ws.relay(&["send", "api.http:7", "--env", "local", "--raw"]);

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(echo(&out)["path"], "/books");
}

#[test]
fn raw_prints_the_body_bytes_unchanged() {
    let ws = Workspace::new(API);

    let out = ws.relay(&["send", "api.http#Raw", "--env", "local", "--raw"]);

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(out.stdout, b"{\"a\":1}");
}

#[test]
fn unknown_request_is_a_usage_error_listing_candidates() {
    let ws = Workspace::new(API);

    let out = ws.relay(&["send", "api.http#Nope", "--env", "local"]);

    assert_eq!(out.status.code(), Some(64));
    let err = stderr(&out);
    assert!(err.contains("usage.unknown_request"), "{err}");
    assert!(
        err.contains("Ping") && err.contains("#2") && err.contains("Dup#1"),
        "{err}"
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn duplicate_names_and_files_with_several_requests_are_ambiguous() {
    let ws = Workspace::new(API);

    for target in ["api.http#Dup", "api.http"] {
        let out = ws.relay(&["send", target, "--env", "local"]);

        assert_eq!(out.status.code(), Some(64), "{target}");
        let err = stderr(&out);
        assert!(err.contains("usage.ambiguous_request"), "{err}");
        assert!(err.contains("Dup#1") && err.contains("Dup#2"), "{err}");
    }
}

#[test]
fn a_line_outside_every_request_is_unknown() {
    let ws = Workspace::new(API);

    let out = ws.relay(&["send", "api.http:999", "--env", "local"]);

    assert_eq!(out.status.code(), Some(64));
    assert!(stderr(&out).contains("usage.unknown_request"));
}

#[test]
fn resolve_errors_exit_three() {
    let ws = Workspace::new(API);

    let out = ws.relay(&["send", "api.http#Ping"]);

    assert_eq!(out.status.code(), Some(3));
    let err = stderr(&out);
    assert!(err.contains("api.http:2"), "{err}");
    assert!(err.contains("resolve.missing_variable"), "{err}");
}

#[test]
fn transport_errors_exit_two() {
    let ws = Workspace::new("GET http://127.0.0.1:1/closed\n");

    let out = ws.relay(&["send", "api.http"]);

    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("transport."), "{}", stderr(&out));
}

#[test]
fn as_curl_prints_a_command_that_sends_the_same_request() {
    let ws = Workspace::new(API);

    let exported = ws.relay(&["send", "api.http#2", "--env", "local", "--as-curl"]);
    assert_eq!(exported.status.code(), Some(0), "{}", stderr(&exported));
    let command = stdout(&exported);
    assert!(
        command.starts_with("curl -L 'http://127.0.0.1:"),
        "{command}"
    );
    assert!(command.contains("-H 'X-Custom: it'\\''s'"), "{command}");

    let via_curl = Command::new("sh")
        .arg("-c")
        .arg(format!("{} -s", command.trim_end()))
        .output()
        .expect("curl runs");
    let via_relay = ws.relay(&["send", "api.http#2", "--env", "local", "--raw"]);

    assert_eq!(via_curl.status.code(), Some(0), "{}", stderr(&via_curl));
    let (curl, relay) = (echo(&via_curl), echo(&via_relay));
    for key in ["method", "target", "bodyText"] {
        assert_eq!(curl[key], relay[key], "{key}");
    }
    for header in ["content-type", "x-custom"] {
        assert_eq!(
            curl["headers"][header], relay["headers"][header],
            "{header}"
        );
    }
}

#[test]
fn writing_request_to_production_needs_yes() {
    let ws =
        Workspace::new("### Create\nPOST {{host}}/books\n\n{}\n\n### Read\nGET {{host}}/books\n");
    std::fs::write(
        ws.path().join("http-client.env.json"),
        format!(r#"{{"prod": {{"host": "{}"}}}}"#, echo_host()),
    )
    .expect("env");

    let refused = ws.relay(&["send", "api.http#Create", "--env", "prod"]);
    let confirmed = ws.relay(&["send", "api.http#Create", "--env", "prod", "--yes"]);
    let reading = ws.relay(&["send", "api.http#Read", "--env", "prod"]);

    assert_eq!(refused.status.code(), Some(64), "{}", stderr(&refused));
    assert!(stderr(&refused).contains("--yes"), "{}", stderr(&refused));
    assert!(stdout(&refused).is_empty());
    assert_eq!(confirmed.status.code(), Some(0), "{}", stderr(&confirmed));
    assert_eq!(reading.status.code(), Some(0), "{}", stderr(&reading));
}

#[test]
fn pre_request_handlers_shape_the_sent_request() {
    let ws = Workspace::new(
        "< {% request.variables.set(\"sig\", crypto.sha1().updateWithText(\"abc\").digest().toHex()); %}\nGET {{host}}/signed?sig={{sig}}\n",
    );

    let out = ws.relay(&["send", "api.http", "--env", "local", "--raw"]);

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        echo(&out)["query"]["sig"][0],
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
}

#[test]
fn a_failing_pre_request_handler_sends_nothing() {
    let ws = Workspace::new("< {%\nthrow new Error(\"no\");\n%}\nGET {{host}}/never\n");

    let out = ws.relay(&["send", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("script.exception: pre-request handler: line 2: Error: no"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn files_of_other_tools_get_one_dialect_line_on_stderr() {
    let ws = Workspace::new("### Ping\n# @sleep 10\nGET {{host}}/ping\n");

    let out = ws.relay(&["send", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stderr(&out),
        "api.http: looks like httpYac, 1 hint, run `relay check api.http` for details\n"
    );
    assert!(!String::from_utf8_lossy(&out.stdout).contains("looks like"));
}

#[test]
fn global_headers_set_by_a_pre_request_handler_are_sent_and_exported() {
    let ws = Workspace::new(
        "### Ping\n< {%\n  client.global.headers.set(\"X-Pre\", \"from-handler\");\n  client.global.headers.set(\"X-Own\", \"global\");\n%}\nGET {{host}}/ping\nX-Own: request\n",
    );

    let sent = ws.relay(&["send", "api.http", "--env", "local", "--raw"]);
    let curl = ws.relay(&["send", "api.http", "--env", "local", "--as-curl"]);

    assert_eq!(sent.status.code(), Some(0), "{}", stderr(&sent));
    let headers = &echo(&sent)["headers"];
    assert_eq!(headers["x-pre"], serde_json::json!(["from-handler"]));
    assert_eq!(
        headers["x-own"],
        serde_json::json!(["request"]),
        "the request's own header wins"
    );
    let command = stdout(&curl);
    assert!(command.contains("-H 'X-Pre: from-handler'"), "{command}");
    assert!(!command.contains("X-Own: global"), "{command}");
    // The handler may have computed a secret: the command comes with the warning, as for private values.
    assert!(
        stderr(&curl).contains("headers a pre-request handler set"),
        "{}",
        stderr(&curl)
    );
}
