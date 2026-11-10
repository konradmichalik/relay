//! Workspace with an echo server for the CLI tests that spawn `relay`, included with `#[path]`.
#![allow(dead_code)]

use std::path::Path;
use std::process::{Command, Output};
use std::sync::OnceLock;

/// One echo server for all tests in this binary, on its own runtime thread.
pub fn echo_host() -> &'static str {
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

pub struct Workspace {
    dir: tempfile::TempDir,
}

impl Workspace {
    /// A repository with `api.http` and a `local` environment pointing at the echo server.
    pub fn new(http: &str) -> Self {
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

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_relay"));
        command
            .current_dir(self.path())
            .args(args)
            .env_remove("NO_COLOR")
            .env_remove("CI");
        command
    }

    pub fn relay(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("relay runs")
    }
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}
