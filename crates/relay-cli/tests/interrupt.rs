//! Ctrl+C during `relay run` (M1-05): stop after the current request, partial summary, exit 130.
#![cfg(unix)]

#[path = "support/mod.rs"]
mod support;

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use support::{Workspace, stdout};

const SLOW_THEN_TWO: &str = "### Slow\nGET {{host}}/slow?__delay=1500\n\n### Two\nGET {{host}}/two\n\n### Three\nGET {{host}}/three\n";

fn interrupt(child: &Child) {
    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(status.success());
}

fn spawn(ws: &Workspace, args: &[&str]) -> Child {
    ws.command(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("relay starts")
}

#[test]
fn ctrl_c_finishes_the_current_request_and_reports_the_rest_as_not_run() {
    let ws = Workspace::new(SLOW_THEN_TWO);
    let child = spawn(
        &ws,
        &[
            "run",
            "api.http",
            "--env",
            "local",
            "--report",
            "json",
            "--report-dir",
            "out",
        ],
    );
    std::thread::sleep(Duration::from_millis(700));

    interrupt(&child);
    let out = child.wait_with_output().expect("relay ends");

    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(130), "{text}");
    assert!(text.contains("  ✓ GET  Slow  200"), "{text}");
    assert!(!text.contains("Two"), "{text}");
    assert!(text.contains("cancelled, 2 requests not run\n"), "{text}");
    let report = std::fs::read_to_string(ws.path().join("out/report.json")).expect("report");
    assert!(report.contains("Slow"), "{report}");
}

#[test]
fn a_second_ctrl_c_exits_at_once() {
    let ws = Workspace::new("### Slow\nGET {{host}}/slow?__delay=5000\n");
    let child = spawn(&ws, &["run", "api.http", "--env", "local"]);
    std::thread::sleep(Duration::from_millis(700));

    interrupt(&child);
    std::thread::sleep(Duration::from_millis(200));
    interrupt(&child);
    let started = std::time::Instant::now();
    let out = child.wait_with_output().expect("relay ends");

    assert_eq!(out.status.code(), Some(130));
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(stdout(&out).is_empty());
}
