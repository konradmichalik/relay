//! Settings › Terminal and the start window's "Install command line tool" (M4-03): CLI status,
//! install and uninstall (`crate::cli_install`), and the local `ijhttp` (concept §6.9).

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::cli_install::{self, CliStatus, LINK_PATH};
use crate::dto::CommandError;

/// `ijhttp --version` starts a JVM; it gets this long before it is killed.
const IJHTTP_TIMEOUT: Duration = Duration::from_secs(10);
/// A GUI app starts with a minimal `PATH`; `ijhttp` needs `java` from one of these.
const TOOL_PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IjhttpInfo {
    pub path: String,
    /// `None` when `--version` failed, timed out or printed nothing recognisable.
    pub version: Option<String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn bundled() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| cli_install::bundled_cli(&exe))
}

fn found(bundled: Option<&Path>) -> Vec<cli_install::Found> {
    cli_install::find(&cli_install::search_dirs(home().as_deref()), bundled)
}

fn current_status() -> CliStatus {
    let bundled = bundled();
    cli_install::status(
        &found(bundled.as_deref()),
        Path::new(LINK_PATH),
        bundled.is_some(),
    )
}

#[tauri::command]
pub async fn cli_status() -> CliStatus {
    current_status()
}

/// Links `/usr/local/bin/relay` to the bundled CLI, with the macOS authorization prompt when the
/// folder is not writable. Refuses with `cli.homebrew`, `cli.conflict`, `cli.not_bundled`,
/// `cli.move_app`; `cli.cancelled` when the prompt is dismissed.
#[tauri::command]
pub async fn install_cli() -> Result<CliStatus, CommandError> {
    tauri::async_runtime::spawn_blocking(|| {
        let bundled = bundled().ok_or_else(|| {
            CommandError::new(
                "cli.not_bundled",
                "this build does not include the command line tool",
            )
        })?;
        cli_install::check_location(&bundled)?;
        let link = Path::new(LINK_PATH);
        cli_install::check_install(&found(Some(&bundled)), link)?;
        cli_install::install(&bundled, link, &elevate)?;
        Ok(current_status())
    })
    .await
    .map_err(|error| CommandError::new("cli.install_failed", error.to_string()))?
}

/// Removes `/usr/local/bin/relay` when it links into this bundle; `cli.not_ours` otherwise.
#[tauri::command]
pub async fn uninstall_cli() -> Result<CliStatus, CommandError> {
    tauri::async_runtime::spawn_blocking(|| {
        let link = Path::new(LINK_PATH);
        cli_install::check_uninstall(&found(bundled().as_deref()), link)?;
        cli_install::uninstall(link, &elevate)?;
        Ok(current_status())
    })
    .await
    .map_err(|error| CommandError::new("cli.install_failed", error.to_string()))?
}

/// The command travels as an argument, so `osascript` never parses it as source; only the shell
/// does, and every path in it is quoted by `cli_install::shell_quote`.
#[cfg(target_os = "macos")]
fn elevate(command: &str) -> Result<(), CommandError> {
    let output = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "do shell script (item 1 of argv) with prompt \"relay wants to change the relay command line tool link.\" with administrator privileges",
            "-e",
            "end run",
            command,
        ])
        .output()
        .map_err(|error| CommandError::new("cli.install_failed", error.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    // -128 is AppleScript's "User canceled".
    if stderr.contains("(-128)") {
        Err(CommandError::new(
            "cli.cancelled",
            "the administrator prompt was cancelled",
        ))
    } else {
        Err(CommandError::new("cli.install_failed", stderr.trim()))
    }
}

#[cfg(not(target_os = "macos"))]
fn elevate(_command: &str) -> Result<(), CommandError> {
    Err(CommandError::new(
        "cli.install_failed",
        format!("{LINK_PATH} is not writable; link the bundled CLI by hand"),
    ))
}

/// The local `ijhttp` with its version, for Settings › Terminal. Runs `ijhttp --version` off the
/// main thread, only when asked.
#[tauri::command]
pub async fn local_ijhttp() -> Option<IjhttpInfo> {
    tauri::async_runtime::spawn_blocking(|| {
        let path = find_ijhttp(&ijhttp_candidates(home().as_deref()))?;
        let version = run_version(&path, IJHTTP_TIMEOUT)
            .as_deref()
            .and_then(parse_ijhttp_version);
        Some(IjhttpInfo {
            path: path.display().to_string(),
            version,
        })
    })
    .await
    .ok()
    .flatten()
}

fn ijhttp_candidates(home: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/ijhttp"),
        PathBuf::from("/usr/local/bin/ijhttp"),
    ];
    if let Some(home) = home {
        candidates.push(home.join(".local/bin/ijhttp"));
        candidates.push(home.join("bin/ijhttp"));
    }
    candidates
}

fn find_ijhttp(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_file()).cloned()
}

/// Stdout of `<path> --version`, or `None` on failure or after `timeout` (the process is killed).
fn run_version(path: &Path, timeout: Duration) -> Option<String> {
    let mut child = Command::new(path)
        .arg("--version")
        .env("PATH", TOOL_PATH)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut stdout = String::new();
    child.stdout.take()?.read_to_string(&mut stdout).ok()?;
    Some(stdout)
}

/// `IntelliJ HTTP Client 2025.2` and `Build: 252.23892.409` become `2025.2 (252.23892.409)`.
fn parse_ijhttp_version(output: &str) -> Option<String> {
    let mut lines = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.next()?;
    let version = first
        .strip_prefix("IntelliJ HTTP Client")
        .map_or(first, str::trim);
    let build = lines.find_map(|line| line.strip_prefix("Build:").map(str::trim));
    Some(match build {
        Some(build) if !version.is_empty() => format!("{version} ({build})"),
        _ => version.to_owned(),
    })
    .filter(|version| !version.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ijhttp_versions_are_read_from_the_first_lines() {
        let full = "IntelliJ HTTP Client 2025.2\nBuild: 252.23892.409\nRuntime version: 17.0.17+0 aarch64\n";

        assert_eq!(
            parse_ijhttp_version(full).as_deref(),
            Some("2025.2 (252.23892.409)")
        );
        assert_eq!(
            parse_ijhttp_version("\nIntelliJ HTTP Client 2024.3\n").as_deref(),
            Some("2024.3")
        );
        assert_eq!(parse_ijhttp_version("1.2.3").as_deref(), Some("1.2.3"));
        assert_eq!(parse_ijhttp_version("  \n"), None);
    }

    #[test]
    fn ijhttp_is_looked_for_in_the_known_places_in_order() {
        let dir = tempfile::tempdir().expect("temp");
        let candidates = ijhttp_candidates(Some(dir.path()));
        assert_eq!(candidates[0], Path::new("/opt/homebrew/bin/ijhttp"));
        assert_eq!(candidates[2], dir.path().join(".local/bin/ijhttp"));

        let local = dir.path().join("a/ijhttp");
        let later = dir.path().join("b/ijhttp");
        std::fs::create_dir_all(later.parent().expect("dir")).expect("dir");
        std::fs::write(&later, "").expect("file");
        assert_eq!(find_ijhttp(&[local.clone(), later.clone()]), Some(later));
        assert_eq!(find_ijhttp(&[local]), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_hanging_version_command_is_killed_after_the_timeout() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("temp");
        let script = |name: &str, body: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("script");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
            path
        };
        let fast = script("fast", "echo 'IntelliJ HTTP Client 2025.2'");
        let slow = script("slow", "sleep 5");

        let started = Instant::now();
        assert_eq!(run_version(&slow, Duration::from_millis(200)), None);
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(
            run_version(&fast, Duration::from_secs(5)).as_deref(),
            Some("IntelliJ HTTP Client 2025.2\n")
        );
    }
}
