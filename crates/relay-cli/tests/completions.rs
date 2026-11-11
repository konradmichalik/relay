use std::process::Command;

fn completions(shell: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_relay"))
        .args(["completions", shell])
        .output()
        .expect("relay runs")
}

#[test]
fn each_shell_prints_a_script_with_the_subcommands() {
    for shell in ["zsh", "bash", "fish"] {
        let output = completions(shell);
        let script = String::from_utf8_lossy(&output.stdout);

        assert!(output.status.success(), "{shell}: {output:?}");
        assert!(output.stderr.is_empty(), "{shell}: stderr not empty");
        for subcommand in ["run", "send", "check", "import", "curl", "completions"] {
            assert!(
                script.contains(subcommand),
                "{shell}: `{subcommand}` missing from the script"
            );
        }
    }
}

#[test]
fn zsh_script_registers_the_relay_binary() {
    let output = completions("zsh");

    assert!(String::from_utf8_lossy(&output.stdout).starts_with("#compdef relay"));
}

#[test]
fn unsupported_shell_is_a_usage_error() {
    let output = completions("powershell");

    assert_eq!(output.status.code(), Some(64));
}
