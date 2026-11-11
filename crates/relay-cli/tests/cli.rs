use std::process::Command;

fn relay() -> Command {
    Command::new(env!("CARGO_BIN_EXE_relay"))
}

#[test]
fn version_prints_name_and_version() {
    let output = relay().arg("--version").output().expect("relay runs");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("relay {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn unknown_flag_exits_with_usage_error() {
    let output = relay().arg("--no-such-flag").output().expect("relay runs");

    assert_eq!(output.status.code(), Some(64));
}

#[test]
fn no_arguments_prints_nothing_and_succeeds() {
    let output = relay().output().expect("relay runs");

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}

#[test]
fn bare_missing_path_stays_an_unknown_subcommand() {
    let output = relay()
        .arg("no-such-path.http")
        .output()
        .expect("relay runs");

    assert_eq!(output.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unrecognized subcommand"));
}

#[test]
fn open_missing_path_is_a_usage_error() {
    let output = relay()
        .args(["open", "/no/such/relay/path"])
        .output()
        .expect("relay runs");

    assert_eq!(output.status.code(), Some(64));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .starts_with("relay: cannot open /no/such/relay/path")
    );
}
