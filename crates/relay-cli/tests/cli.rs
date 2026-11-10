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
