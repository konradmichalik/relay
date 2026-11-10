use std::path::{Path, PathBuf};

use relay_core::engine::HttpEngine;
use relay_core::report::{CheckStatus, Outcome, exit_code};
use relay_core::runner::{RunOptions, Runner};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn start_echo() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(relay_echo_server::serve(
        listener,
        relay_echo_server::State::default(),
    ));
    format!("http://{addr}")
}

fn env_file(dir: &Path, host: &str) -> PathBuf {
    let path = dir.join("http-client.env.json");
    std::fs::write(&path, format!(r#"{{"local": {{"host": "{host}"}}}}"#)).expect("write env");
    path
}

fn options(workspace: PathBuf, public_env: PathBuf) -> RunOptions {
    let fixtures = repo_root().join("fixtures/project");
    RunOptions {
        environment: Some("local".to_owned()),
        public_env_file: Some(public_env),
        private_env_file: Some(fixtures.join("http-client.private.env.json")),
        ..RunOptions::new(workspace)
    }
}

#[tokio::test]
async fn project_fixtures_pass_against_the_echo_server() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = repo_root().canonicalize().expect("root");
    let files: Vec<PathBuf> = ["auth", "catalog", "loans", "shelves"]
        .iter()
        .map(|name| workspace.join(format!("fixtures/project/{name}.http")))
        .collect();
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        options(workspace, env_file(temp.path(), &host)),
    );

    let summary = runner.run(&files).await.expect("run");

    let not_passed: Vec<_> = summary
        .results
        .iter()
        .filter(|r| r.outcome() != Outcome::Passed)
        .map(|r| (r.id.clone(), r.error.clone(), r.checks.clone()))
        .collect();
    assert!(not_passed.is_empty(), "{not_passed:#?}");
    assert_eq!(summary.results.len(), 31);
    assert_eq!(exit_code(&summary), 0);
    let checks = summary.results.iter().flat_map(|r| &r.checks).count();
    assert_eq!(checks, 22);
    assert!(
        summary
            .results
            .iter()
            .any(|r| r.globals_set.iter().any(|g| g == "token"))
    );
}

/// Every `.http` file in `fixtures/docs`, and the number of `client.test` calls
/// in them and their handler files.
fn doc_fixtures() -> (Vec<PathBuf>, usize) {
    let dir = repo_root()
        .join("fixtures/docs")
        .canonicalize()
        .expect("docs");
    let mut files = Vec::new();
    let mut tests = 0;
    for path in [dir.clone(), dir.join("handlers")]
        .iter()
        .flat_map(|d| std::fs::read_dir(d).expect("fixture dir"))
        .map(|entry| entry.expect("dir entry").path())
    {
        let ext = path.extension().and_then(|e| e.to_str());
        if matches!(ext, Some("http" | "js")) {
            let text = std::fs::read_to_string(&path).expect("fixture");
            tests += text.matches("client.test(").count();
        }
        if ext == Some("http") {
            files.push(path);
        }
    }
    files.sort();
    (files, tests)
}

#[tokio::test]
async fn doc_fixtures_pass_and_every_handler_runs() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let (files, tests) = doc_fixtures();
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        RunOptions {
            environment: Some("local".to_owned()),
            public_env_file: Some(env_file(temp.path(), &host)),
            ..RunOptions::new(repo_root().canonicalize().expect("root"))
        },
    );

    let summary = runner.run(&files).await.expect("run");

    let not_passed: Vec<_> = summary
        .results
        .iter()
        .filter(|r| r.outcome() != Outcome::Passed)
        .map(|r| (r.id.clone(), r.error.clone(), r.checks.clone()))
        .collect();
    assert!(not_passed.is_empty(), "{not_passed:#?}");
    assert_eq!(exit_code(&summary), 0);
    let checks = summary.results.iter().flat_map(|r| &r.checks).count();
    assert!(tests > 0, "no client.test calls found in fixtures/docs");
    assert_eq!(checks, tests, "every client.test in fixtures/docs ran once");
}

#[tokio::test]
async fn failing_assertions_and_transport_errors_end_up_in_the_summary() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = temp.path().join("broken.http");
    std::fs::write(
        &http,
        "### Wrong status\nGET {{host}}/x?__status=500\n\n> {%\n  client.test(\"is ok\", () => client.assert(response.status === 200, \"not ok\"));\n%}\n\n### Unreachable\nGET http://127.0.0.1:1/\n\n### Missing variable\nGET {{host}}/{{nope}}\n",
    )
    .expect("write http");
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        RunOptions {
            environment: Some("local".to_owned()),
            public_env_file: Some(env_file(temp.path(), &host)),
            ..RunOptions::new(temp.path().canonicalize().expect("temp"))
        },
    );

    let summary = runner.run(&[http]).await.expect("run");

    let [failed, unreachable, missing] = summary.results.as_slice() else {
        panic!("expected three results: {summary:#?}");
    };
    assert_eq!(failed.id, "broken.http#Wrong status");
    assert_eq!(failed.line, 2);
    assert_eq!(failed.checks[0].status, CheckStatus::Failed);
    assert_eq!(failed.checks[0].message.as_deref(), Some("not ok"));
    assert_eq!(
        unreachable.error.as_ref().map(|e| e.kind.as_str()),
        Some("transport.refused")
    );
    assert_eq!(
        missing.error.as_ref().map(|e| e.kind.as_str()),
        Some("resolve.missing_variable")
    );
    assert_eq!(exit_code(&summary), 3);
}

#[tokio::test]
async fn resolver_warnings_end_up_in_the_result() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let http = temp.path().join("warn.http");
    std::fs::write(
        &http,
        "### Ping\n@token = {{undefined}}\nGET {{host}}/ping\nAuthorization: Bearer {{token}}\n",
    )
    .expect("write http");
    let runner = Runner::new(
        HttpEngine::new().expect("engine"),
        RunOptions {
            environment: Some("local".to_owned()),
            public_env_file: Some(env_file(temp.path(), &host)),
            ..RunOptions::new(temp.path().canonicalize().expect("temp"))
        },
    );

    let summary = runner.run(&[http]).await.expect("run");

    let [ping] = summary.results.as_slice() else {
        panic!("expected one result: {summary:#?}");
    };
    assert_eq!(ping.outcome(), Outcome::Passed, "{ping:#?}");
    let [warning] = ping.warnings.as_slice() else {
        panic!("expected one warning: {ping:#?}");
    };
    assert_eq!(warning.kind, "resolve.missing_variable");
    assert_eq!(warning.line, 2);
    assert!(warning.message.contains("undefined"), "{warning:?}");
    assert_eq!(exit_code(&summary), 0);
}
