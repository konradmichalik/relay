use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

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
            format!(
                r#"{{"local": {{"host": "{}"}}, "staging": {{"host": "x"}}}}"#,
                echo_host()
            ),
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

    fn report(&self, name: &str) -> PathBuf {
        self.path().join("out").join(name)
    }
}

const PASSING: &str = "### Ping\nGET {{host}}/ping\n\n> {%\n  client.test(\"ok\", () => client.assert(response.status === 200, \"status\"));\n%}\n";
const FAILING: &str = "### Ping\nGET {{host}}/ping?__status=500\n\n> {%\n  client.test(\"ok\", () => client.assert(response.status === 200, \"status\"));\n%}\n";

#[test]
fn passing_run_exits_zero_and_writes_a_json_report() {
    let ws = Workspace::new(PASSING);

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "json",
        "--report-dir",
        "out",
    ]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(ws.report("report.json")).expect("report"))
            .expect("json");
    assert_eq!(json["schemaVersion"], 1);
    assert_eq!(json["run"]["counts"]["passed"], 1);
    assert_eq!(json["results"][0]["id"], "api.http#Ping");
}

#[test]
fn failed_check_exits_one_and_report_defaults_to_junit() {
    let ws = Workspace::new(FAILING);

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "--report-dir",
        "out",
    ]);

    assert_eq!(out.status.code(), Some(1));
    let xml = std::fs::read_to_string(ws.report("report.xml")).expect("junit");
    assert!(xml.contains("failures=\"1\""), "{xml}");
}

#[test]
fn folder_argument_runs_every_http_file() {
    let ws = Workspace::new(PASSING);
    std::fs::create_dir(ws.path().join("more")).expect("dir");
    std::fs::write(ws.path().join("more/second.http"), PASSING).expect("second");

    let out = ws.relay(&["run", ".", "--env", "local", "--json"]);

    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json on stdout");
    assert_eq!(json["run"]["counts"]["requests"], 2);
}

#[test]
fn unknown_environment_is_a_usage_error_naming_the_available_ones() {
    let ws = Workspace::new(PASSING);

    let out = ws.relay(&["run", "api.http", "--env", "nope"]);

    assert_eq!(out.status.code(), Some(64));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("local") && stderr.contains("staging"),
        "{stderr}"
    );
}

#[test]
fn missing_variable_exits_three() {
    let ws = Workspace::new("GET {{host}}/{{nope}}\n");

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn cli_variables_are_substituted() {
    let ws = Workspace::new(
        "### Q\nGET {{host}}/q?v={{v}}\n\n> {%\n  client.test(\"v\", () => client.assert(response.body.query.v[0] === \"42\", \"v\"));\n%}\n",
    );

    let out = ws.relay(&["run", "api.http", "--env", "local", "-V", "v=42"]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn human_output_lists_requests_and_failed_checks() {
    let ws = Workspace::new(FAILING);

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("api.http"), "{stdout}");
    assert!(stdout.contains("Ping"), "{stdout}");
    assert!(stdout.contains("500"), "{stdout}");
    assert!(
        stdout.contains("ok") && stdout.contains("status"),
        "{stdout}"
    );
    assert!(stdout.contains("1 failed"), "{stdout}");
}

#[test]
fn human_output_follows_the_runner_view() {
    let ws = Workspace::new(FAILING);

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "--report-dir",
        "out",
    ]);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines[0].starts_with("api.http  1 request"), "{stdout}");
    assert!(lines[1].starts_with("  ✕ GET  Ping  500 · "), "{stdout}");
    assert!(lines[1].ends_with(" · 1 check"), "{stdout}");
    assert_eq!(lines[2], "      ✕ “ok” failed: status");
    assert_eq!(lines[3], "        at api.http:5");
    assert!(stdout.contains("Report: out/report.xml"), "{stdout}");
}

#[test]
fn human_output_names_unnamed_requests_by_position_and_counts_errors() {
    let ws = Workspace::new("GET {{host}}/a\n\n###\nGET http://127.0.0.1:1/\n");

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("  ✓ GET  #1  200"), "{stdout}");
    assert!(
        stdout.contains("      transport.refused: ")
            && !stdout.contains("transport.refused: transport.refused"),
        "{stdout}"
    );
    assert!(stdout.contains("· 1 error ·"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn report_replaces_a_symlinked_report_file_instead_of_writing_through_it() {
    let ws = Workspace::new(PASSING);
    let victim = ws.path().join("victim.sh");
    std::fs::write(&victim, "original").expect("victim");
    std::fs::create_dir(ws.path().join("out")).expect("out");
    std::os::unix::fs::symlink("../victim.sh", ws.report("report.json")).expect("symlink");

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "json",
        "--report-dir",
        "out",
    ]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&victim).expect("victim"),
        "original"
    );
    let written = std::fs::symlink_metadata(ws.report("report.json")).expect("report");
    assert!(written.file_type().is_file());
}

#[cfg(unix)]
#[test]
fn report_refuses_a_symlinked_report_dir() {
    let ws = Workspace::new(PASSING);
    std::fs::create_dir(ws.path().join("elsewhere")).expect("elsewhere");
    std::os::unix::fs::symlink("elsewhere", ws.path().join("out")).expect("symlink");

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "json",
        "--report-dir",
        "out",
    ]);

    assert_eq!(out.status.code(), Some(64));
    assert!(!ws.path().join("elsewhere/report.json").exists());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("symlink"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn report_refuses_a_symlinked_parent_of_the_report_dir() {
    let ws = Workspace::new(PASSING);
    std::fs::create_dir(ws.path().join("elsewhere")).expect("elsewhere");
    std::os::unix::fs::symlink("elsewhere", ws.path().join("link")).expect("symlink");

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "json",
        "--report-dir",
        "link/out",
    ]);

    assert_eq!(out.status.code(), Some(64));
    assert!(!ws.path().join("elsewhere/out").exists());
}

#[test]
fn folder_without_requests_is_a_usage_error() {
    let ws = Workspace::new(PASSING);
    std::fs::create_dir(ws.path().join("empty")).expect("dir");

    let out = ws.relay(&[
        "run",
        "empty",
        "--env",
        "local",
        "--report",
        "json",
        "--report-dir",
        "out",
    ]);

    assert_eq!(out.status.code(), Some(64));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("relay: no requests found in empty"),
        "{stderr}"
    );
    assert!(!ws.report("report.json").exists());
}

#[test]
fn file_with_only_comments_is_a_usage_error() {
    let ws = Workspace::new("# nothing to send\n// still nothing\n");

    let out = ws.relay(&["run", "api.http", "--env", "local", "--json"]);

    assert_eq!(out.status.code(), Some(64));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("relay: no requests found in api.http"),
        "{stderr}"
    );
}

#[test]
fn human_output_shows_resolver_warnings_without_changing_the_exit_code() {
    let ws = Workspace::new(
        "### Ping\n@token = {{undefined}}\nGET {{host}}/ping\nAuthorization: Bearer {{token}}\n",
    );

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(lines[1].starts_with("  ✓ GET  Ping  200"), "{stdout}");
    assert!(
        lines[2].starts_with("      ⚠ resolve.missing_variable: ")
            && lines[2].contains("undefined"),
        "{stdout}"
    );
    assert_eq!(lines[3], "        at api.http:2");
}

#[test]
fn human_output_tells_duplicate_names_apart() {
    let ws = Workspace::new(
        "### Dup\nGET {{host}}/a\n\n### Dup\nGET {{host}}/b\n\n### Unique\nGET {{host}}/c\n",
    );

    let out = ws.relay(&["run", "api.http", "--env", "local"]);

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("  ✓ GET  Dup#1  200"), "{stdout}");
    assert!(stdout.contains("  ✓ GET  Dup#2  200"), "{stdout}");
    assert!(stdout.contains("  ✓ GET  Unique  200"), "{stdout}");
}

#[test]
fn closed_stdout_does_not_panic() {
    let ws = Workspace::new(PASSING);
    let mut child = Command::new(env!("CARGO_BIN_EXE_relay"))
        .current_dir(ws.path())
        .args(["run", "api.http", "--env", "local", "--json"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("relay starts");
    drop(child.stdout.take());

    let out = child.wait_with_output().expect("relay ends");

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert_eq!(out.status.code(), Some(0), "{stderr}");
}

#[test]
fn json_report_keeps_the_documented_field_order() {
    let ws = Workspace::new(PASSING);

    let out = ws.relay(&["run", "api.http", "--env", "local", "--json"]);

    let stdout = String::from_utf8_lossy(&out.stdout);
    let at = |key: &str| stdout.find(&format!("\"{key}\"")).expect(key);
    assert!(at("schemaVersion") < at("tool"), "{stdout}");
    assert!(at("tool") < at("run"), "{stdout}");
    assert!(at("run") < at("results"), "{stdout}");
}

/// Requests recorded by the echo server under `run`, see the echo server README.
fn recorded(run: &str) -> usize {
    use std::io::{Read, Write};
    let addr = echo_host().trim_start_matches("http://");
    let mut stream = std::net::TcpStream::connect(addr).expect("connect");
    write!(
        stream,
        "GET /__runs/{run} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .expect("write");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("read");
    let (_, body) = raw.split_once("\r\n\r\n").expect("http response");
    let runs: serde_json::Value = serde_json::from_str(body).expect("json body");
    runs.as_array().map_or(0, Vec::len)
}

/// A workspace whose environments all point at the echo server; requests carry `run` as id.
fn production_workspace(run: &str, requests: &[&str]) -> Workspace {
    let http: Vec<String> = requests
        .iter()
        .map(|method| format!("{method} {{{{host}}}}/x\nX-Conformance-Run: {run}\n"))
        .collect();
    let ws = Workspace::new(&http.join("\n###\n"));
    let envs: Vec<String> = ["prod", "prod-eu", "product", "customer"]
        .iter()
        .map(|name| format!(r#""{name}": {{"host": "{}"}}"#, echo_host()))
        .collect();
    std::fs::write(
        ws.path().join("http-client.env.json"),
        format!("{{{}}}", envs.join(", ")),
    )
    .expect("env");
    ws
}

#[test]
fn production_write_without_a_tty_needs_yes_and_sends_nothing() {
    let ws = production_workspace("guard-no-yes", &["GET", "POST", "DELETE"]);

    let out = ws.relay(&["run", "api.http", "--env", "prod-eu"]);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(64), "{stderr}");
    assert!(stderr.contains("--yes"), "{stderr}");
    assert!(
        stderr.contains("2 writing requests (POST, DELETE)"),
        "{stderr}"
    );
    assert!(stderr.contains("\"prod-eu\""), "{stderr}");
    assert_eq!(recorded("guard-no-yes"), 0);
}

#[test]
fn production_write_with_yes_is_sent() {
    let ws = production_workspace("guard-yes", &["POST"]);

    let out = ws.relay(&["run", "api.http", "--env", "prod", "--yes"]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(recorded("guard-yes"), 1);
}

#[test]
fn read_only_production_run_needs_no_confirmation() {
    let ws = production_workspace("guard-read", &["GET", "HEAD"]);

    let out = ws.relay(&["run", "api.http", "--env", "prod"]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(recorded("guard-read"), 2);
}

#[test]
fn names_that_only_contain_prod_are_not_production() {
    let ws = production_workspace("guard-product", &["PUT"]);

    let out = ws.relay(&["run", "api.http", "--env", "product"]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(recorded("guard-product"), 1);
}

#[test]
fn production_pattern_replaces_the_default() {
    let ws = production_workspace("guard-pattern", &["PATCH"]);

    let guarded = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "customer",
        "--production-pattern",
        "customer|live",
    ]);
    let unguarded = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "prod",
        "--production-pattern",
        "customer|live",
    ]);

    assert_eq!(guarded.status.code(), Some(64));
    assert_eq!(
        unguarded.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&unguarded.stderr)
    );
    assert_eq!(recorded("guard-pattern"), 1);
}

#[test]
fn empty_production_pattern_is_a_usage_error() {
    let ws = production_workspace("guard-empty", &["POST"]);

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "prod",
        "--production-pattern",
        "",
    ]);

    assert_eq!(out.status.code(), Some(64));
    assert_eq!(recorded("guard-empty"), 0);
}

const PRIVATE_IN_QUERY: &str = "### Ping\nGET {{host}}/ping?token={{token}}&v={{visible}}\n\n> {%\n  client.test(\"echo\", () => client.assert(false, \"sent \" + response.body.target));\n%}\n";

fn masking_run(ws: &Workspace, extra: &[&str]) -> (String, String, String) {
    let mut args = vec![
        "run",
        "api.http",
        "--env",
        "local",
        "-P",
        "token=SUPERSECRET",
        "-V",
        "visible=PUBLICVALUE",
        "--report-dir",
        "out",
    ];
    args.extend_from_slice(extra);
    let human = ws.relay(&args);
    assert_eq!(
        human.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&human.stderr)
    );
    let json = ws.relay(&[args.as_slice(), &["--json", "--report", "junit"]].concat());
    let junit = std::fs::read_to_string(ws.report("report.xml")).expect("junit");
    (
        String::from_utf8_lossy(&human.stdout).into_owned(),
        String::from_utf8_lossy(&json.stdout).into_owned(),
        junit,
    )
}

#[test]
fn private_values_are_masked_in_every_output() {
    let ws = Workspace::new(PRIVATE_IN_QUERY);

    let (human, json, junit) = masking_run(&ws, &[]);
    let report = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "-P",
        "token=SUPERSECRET",
        "-V",
        "visible=PUBLICVALUE",
        "--report",
        "json",
        "--report-dir",
        "out",
    ]);
    assert_eq!(report.status.code(), Some(1));
    let json_report = std::fs::read_to_string(ws.report("report.json")).expect("json report");

    for (name, text) in [
        ("stdout", &human),
        ("--json", &json),
        ("junit", &junit),
        ("report.json", &json_report),
    ] {
        assert!(!text.contains("SUPERSECRET"), "{name}: {text}");
        assert!(text.contains("token=***"), "{name}: {text}");
    }
    assert!(human.contains("PUBLICVALUE"), "{human}");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("json");
    let url = parsed["results"][0]["request"]["url"]
        .as_str()
        .expect("url");
    assert!(url.ends_with("/ping?token=***&v=PUBLICVALUE"), "{url}");
}

#[test]
fn show_secrets_turns_masking_off() {
    let ws = Workspace::new(PRIVATE_IN_QUERY);

    let (human, json, junit) = masking_run(&ws, &["--show-secrets"]);

    for (name, text) in [("stdout", &human), ("--json", &json), ("junit", &junit)] {
        assert!(text.contains("token=SUPERSECRET"), "{name}: {text}");
    }
}

#[test]
fn bail_stops_after_the_first_request_that_does_not_pass() {
    let ws = Workspace::new(&format!("{FAILING}\n{FAILING}\n{PASSING}"));

    let out = ws.relay(&["run", "api.http", "--env", "local", "--bail", "--json"]);
    let all = ws.relay(&["run", "api.http", "--env", "local", "--json"]);

    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    let all: serde_json::Value = serde_json::from_slice(&all.stdout).expect("json");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json["run"]["counts"]["requests"], 1);
    assert_eq!(all["run"]["counts"]["requests"], 3);
}

#[test]
fn ijhttp_flag_spellings_are_accepted() {
    let ws = Workspace::new(
        "GET {{host}}/ping?a={{a}}&b={{b}}&c={{c}}&d={{d}}\n\n> {%\n  client.test(\"ok\", () => client.assert(response.body.target === \"/ping?a=1&b=2&c=3&d=4\", \"values\"));\n%}\n",
    );
    std::fs::write(
        ws.path().join("public.json"),
        format!(r#"{{"dev": {{"host": "{}", "a": "1"}}}}"#, echo_host()),
    )
    .expect("public");
    std::fs::write(ws.path().join("private.json"), r#"{"dev": {"b": "2"}}"#).expect("private");

    let out = ws.relay(&[
        "run",
        "--no-progress",
        "-r",
        "-e",
        "dev",
        "-v",
        "public.json",
        "-p",
        "private.json",
        "--env-variables",
        "c=3",
        "--private-env-variables",
        "d=4",
        "api.http",
    ]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(ws.path().join("reports/report.xml").exists());
}

const HTTPYAC: &str = "### Ping\n# @sleep 10\nGET {{host}}/ping\n";

#[test]
fn files_of_other_tools_get_one_dialect_line_in_human_output() {
    let ws = Workspace::new(HTTPYAC);

    let out = ws.relay(&[
        "run",
        "api.http",
        "--env",
        "local",
        "--report",
        "junit",
        "--report-dir",
        "out",
    ]);

    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(
        text.lines()
            .filter(|line| line.contains("looks like"))
            .collect::<Vec<_>>(),
        vec!["api.http: looks like httpYac, 1 hint, run `relay check api.http` for details"],
        "{text}"
    );
    let junit = std::fs::read_to_string(ws.report("report.xml")).expect("junit");
    assert!(!junit.contains("looks like"), "{junit}");
}

#[test]
fn json_output_has_no_dialect_line() {
    let ws = Workspace::new(HTTPYAC);

    let out = ws.relay(&["run", "api.http", "--env", "local", "--json"]);

    let _: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json only");
    assert!(!String::from_utf8_lossy(&out.stdout).contains("looks like"));
}
