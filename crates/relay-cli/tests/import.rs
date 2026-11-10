use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn relay(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_relay"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("relay runs")
}

const CURL: &str = "curl 'https://api.example.com/v1/login?lang=en' \\\n  -H 'Accept: application/json' \\\n  -H 'X-Request-Id: 42' \\\n  -u 'alice:s3cret' \\\n  --data-raw '{\"remember\":true}' \\\n  -H 'Content-Type: application/json' \\\n  --compressed";

const BLOCK: &str = "### Imported from curl\n\
POST https://api.example.com/v1/login?lang=en\n\
Accept: application/json\n\
X-Request-Id: 42\n\
Content-Type: application/json\n\
Authorization: Basic alice s3cret\n\
\n\
{\"remember\":true}\n";

#[test]
fn imports_a_realistic_command_to_stdout_with_notes_on_stderr() {
    let dir = tempfile::tempdir().expect("tempdir");

    let out = relay(dir.path(), &["import", "curl", CURL]);

    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), BLOCK);
    assert!(String::from_utf8_lossy(&out.stderr).contains("--compressed"));
}

#[test]
fn appends_to_a_file_separated_by_a_blank_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join(".git")).expect("git marker");
    let file = dir.path().join("api.http");
    std::fs::write(&file, "### Ping\nGET https://api.example.com/ping").expect("http");

    let out = relay(dir.path(), &["import", "curl", CURL, "--to", "api.http"]);

    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    let content = std::fs::read_to_string(&file).expect("read");
    assert_eq!(
        content,
        format!("### Ping\nGET https://api.example.com/ping\n\n{BLOCK}")
    );
    let check = relay(dir.path(), &["check", "api.http"]);
    assert_eq!(
        check.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}

#[test]
fn creates_the_target_file_when_missing() {
    let dir = tempfile::tempdir().expect("tempdir");

    let out = relay(dir.path(), &["import", "curl", CURL, "--to", "new.http"]);

    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("new.http")).expect("read"),
        BLOCK
    );
}

#[test]
fn reads_the_command_from_stdin_without_argument() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut child = Command::new(env!("CARGO_BIN_EXE_relay"))
        .current_dir(dir.path())
        .args(["import", "curl"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("relay runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(CURL.as_bytes())
        .expect("write");

    let out = child.wait_with_output().expect("relay ends");

    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), BLOCK);
}

#[test]
fn invalid_commands_are_usage_errors() {
    let dir = tempfile::tempdir().expect("tempdir");

    for command in ["curl 'unterminated", "curl -X POST", "wget https://x"] {
        let out = relay(dir.path(), &["import", "curl", command]);

        assert_eq!(out.status.code(), Some(64), "{command}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("usage.invalid_curl"),
            "{command}"
        );
    }
}
