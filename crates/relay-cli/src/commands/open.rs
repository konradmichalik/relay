//! `relay open [PATH]` and the bare `relay <PATH>` shortcut: hand a folder or file to the desktop app.
//!
//! The only handoff path is the `relay://open?path=…` URL (D13): Launch Services (macOS) or
//! `xdg-open` (Linux) delivers it to the running app or starts the app first.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;

use crate::EXIT_USAGE;

/// Bundle identifier of the desktop app (`app/src-tauri/tauri.conf.json`).
#[cfg(target_os = "macos")]
const APP_BUNDLE_ID: &str = "io.github.konradmichalik.relay";

/// File to append handoff timestamps to, read by `scripts/measure-open.sh`.
const TRACE_VAR: &str = "RELAY_TRACE_OPEN";

#[derive(Args)]
pub struct OpenArgs {
    /// Folder or file to open in the app.
    #[arg(default_value = ".")]
    path: PathBuf,
}

/// Why the URL could not be handed to the app.
#[derive(Debug)]
pub enum OpenError {
    /// The opener ran but no app handles `relay://`.
    NoHandler,
    /// The opener itself could not be started.
    Spawn(String, std::io::Error),
}

pub fn execute(args: &OpenArgs) -> u8 {
    execute_with(args, system_open)
}

/// `execute` with the URL opener injected, so tests never launch an app.
pub fn execute_with(args: &OpenArgs, opener: impl FnOnce(&str) -> Result<(), OpenError>) -> u8 {
    trace("cli-start");
    let path = match std::fs::canonicalize(&args.path) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("relay: cannot open {}: {error}", args.path.display());
            return EXIT_USAGE;
        }
    };
    match opener(&open_url(&path)) {
        Ok(()) => 0,
        Err(OpenError::NoHandler) => {
            eprintln!("relay: relay app not found (no handler for relay:// URLs)");
            EXIT_USAGE
        }
        Err(OpenError::Spawn(program, error)) => {
            eprintln!("relay: relay app not found ({program} could not be started: {error})");
            EXIT_USAGE
        }
    }
}

/// `relay://open?path=<absolute path>`, every byte outside the unreserved set and `/` percent-encoded.
pub fn open_url(path: &Path) -> String {
    let mut url = String::from("relay://open?path=");
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

/// Inserts `open` before the first positional argument when it is an existing path and not a
/// subcommand, so `relay <PATH>` means `relay open <PATH>` (concept §8.1). Everything else is
/// left for clap, which keeps today's errors for unknown subcommands.
pub fn route_bare_path(
    args: Vec<OsString>,
    subcommands: &[String],
    exists: impl Fn(&Path) -> bool,
) -> Vec<OsString> {
    let mut index = 1;
    while let Some(arg) = args.get(index) {
        if arg == "--" {
            return args;
        }
        if arg == "--color" {
            index += 2;
            continue;
        }
        if arg.as_encoded_bytes().starts_with(b"-") {
            index += 1;
            continue;
        }
        let is_subcommand = arg.to_str().is_some_and(|name| {
            name == "help" || subcommands.iter().any(|command| command == name)
        });
        if is_subcommand || !exists(Path::new(arg)) {
            return args;
        }
        let mut routed = args;
        routed.insert(index, OsString::from("open"));
        return routed;
    }
    args
}

fn system_open(url: &str) -> Result<(), OpenError> {
    let mut command = opener_command(url);
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .map_err(|error| OpenError::Spawn(program, error))?;
    if status.success() {
        Ok(())
    } else {
        Err(OpenError::NoHandler)
    }
}

#[cfg(target_os = "macos")]
fn opener_command(url: &str) -> Command {
    let mut command = Command::new("open");
    command.args(["-b", APP_BUNDLE_ID]);
    // `open` does not pass the environment to an app it starts, so the trace switch is forwarded.
    if let Some(trace) = std::env::var_os(TRACE_VAR) {
        let mut env = OsString::from(format!("{TRACE_VAR}="));
        env.push(trace);
        command.arg("--env").arg(env);
    }
    // `open` explains a missing app with a Launch Services error; relay prints its own message.
    command
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command
}

#[cfg(not(target_os = "macos"))]
fn opener_command(url: &str) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(url).stdout(std::process::Stdio::null());
    command
}

/// Appends `<event> <unix µs>` to the file in `RELAY_TRACE_OPEN`; the app writes the receiving end.
fn trace(event: &str) {
    let Some(file) = std::env::var_os(TRACE_VAR) else {
        return;
    };
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros());
    if let Ok(mut log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = writeln!(log, "{event} {micros}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn subcommands() -> Vec<String> {
        ["run", "send", "check", "import", "completions", "open"]
            .map(String::from)
            .to_vec()
    }

    fn route(args: &[&str], existing: &[&str]) -> Vec<OsString> {
        route_bare_path(os(args), &subcommands(), |path| {
            existing.iter().any(|known| Path::new(known) == path)
        })
    }

    #[test]
    fn url_keeps_plain_paths_readable() {
        assert_eq!(
            open_url(Path::new("/Users/me/api-v2/books_1.http")),
            "relay://open?path=/Users/me/api-v2/books_1.http"
        );
    }

    #[test]
    fn url_encodes_reserved_and_non_ascii_bytes() {
        assert_eq!(
            open_url(Path::new("/tmp/a b&c=d?e#f%+ü")),
            "relay://open?path=/tmp/a%20b%26c%3Dd%3Fe%23f%25%2B%C3%BC"
        );
    }

    #[test]
    fn existing_bare_path_routes_to_open() {
        assert_eq!(route(&["relay", "."], &["."]), os(&["relay", "open", "."]));
        assert_eq!(
            route(&["relay", "--color", "never", "api"], &["api"]),
            os(&["relay", "--color", "never", "open", "api"])
        );
        assert_eq!(
            route(&["relay", "--color=never", "api"], &["api"]),
            os(&["relay", "--color=never", "open", "api"])
        );
    }

    #[test]
    fn subcommand_wins_over_a_folder_with_its_name() {
        assert_eq!(
            route(&["relay", "run", "x"], &["run"]),
            os(&["relay", "run", "x"])
        );
        assert_eq!(route(&["relay", "help"], &["help"]), os(&["relay", "help"]));
        assert_eq!(
            route(&["relay", "./run"], &["./run"]),
            os(&["relay", "open", "./run"])
        );
    }

    #[test]
    fn missing_paths_and_no_arguments_are_left_to_clap() {
        assert_eq!(route(&["relay", "nope"], &[]), os(&["relay", "nope"]));
        assert_eq!(route(&["relay"], &[]), os(&["relay"]));
        assert_eq!(
            route(&["relay", "--version"], &[]),
            os(&["relay", "--version"])
        );
        assert_eq!(
            route(&["relay", "--", "api"], &["api"]),
            os(&["relay", "--", "api"])
        );
    }

    #[test]
    fn opener_receives_the_url_of_the_absolute_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let expected = open_url(&std::fs::canonicalize(dir.path()).expect("canonical"));
        let mut seen = None;
        let code = execute_with(
            &OpenArgs {
                path: dir.path().to_path_buf(),
            },
            |url| {
                seen = Some(url.to_owned());
                Ok(())
            },
        );

        assert_eq!(code, 0);
        assert_eq!(seen, Some(expected));
    }

    #[test]
    fn missing_path_is_a_usage_error_without_opening() {
        let code = execute_with(
            &OpenArgs {
                path: PathBuf::from("/no/such/relay/path"),
            },
            |_| panic!("opener must not run"),
        );

        assert_eq!(code, EXIT_USAGE);
    }

    #[test]
    fn missing_app_is_a_usage_error() {
        let args = OpenArgs {
            path: PathBuf::from("."),
        };

        assert_eq!(
            execute_with(&args, |_| Err(OpenError::NoHandler)),
            EXIT_USAGE
        );
        assert_eq!(
            execute_with(&args, |_| Err(OpenError::Spawn(
                "xdg-open".into(),
                std::io::Error::from(std::io::ErrorKind::NotFound)
            ))),
            EXIT_USAGE
        );
    }
}
