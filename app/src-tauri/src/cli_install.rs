//! "Install command line tool" (M4-03, concept §14): a `relay` link in `/usr/local/bin` to the CLI
//! the bundle carries as the `relay-cli` sidecar (`bundle.externalBin`, `scripts/bundle-cli.sh`).
//!
//! A Homebrew install wins (D14): the app then installs nothing. A `relay` the app did not link is
//! never replaced or removed; the caller gets the conflict instead. GUI apps do not inherit the
//! login shell's `PATH`, so the known install locations are checked one by one.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::dto::CommandError;

/// File name of the sidecar next to the app executable (`Contents/MacOS/relay-cli`). Not `relay`,
/// so it can never clash with the app's own executable, whatever that is named.
pub const SIDECAR_NAME: &str = "relay-cli";
/// Where "Install" puts the link, as editors do for their command line tools.
pub const LINK_PATH: &str = "/usr/local/bin/relay";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CliState {
    /// A link into this app bundle.
    Installed,
    /// A link to the sidecar of another copy of the app, typically one that was moved or deleted.
    Stale,
    /// A `relay` that resolves into a Homebrew Cellar.
    Homebrew,
    /// Any other `relay`, for example from the shell installer in `~/.cargo/bin`.
    Other,
    NotInstalled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    pub state: CliState,
    /// The `relay` the state is about; `None` when not installed.
    pub path: Option<String>,
    /// Where "Install" puts the link.
    pub link_path: String,
    /// This build carries a usable CLI; `false` in builds made without `scripts/bundle-cli.sh`.
    pub bundled: bool,
}

/// One `relay` found in a known location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub state: CliState,
}

/// Directories a `relay` is looked for in, in `PATH` order of a usual macOS shell.
pub fn search_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    if let Some(home) = home {
        dirs.push(home.join(".cargo/bin"));
        dirs.push(home.join(".local/bin"));
    }
    dirs
}

/// The sidecar next to `exe`, canonical, or `None` when it is missing or the empty stub that
/// `build.rs` writes for builds without the real CLI.
pub fn bundled_cli(exe: &Path) -> Option<PathBuf> {
    let name = format!("{SIDECAR_NAME}{}", std::env::consts::EXE_SUFFIX);
    let path = exe.parent()?.join(name).canonicalize().ok()?;
    let metadata = fs::metadata(&path).ok()?;
    (metadata.is_file() && metadata.len() > 0 && is_executable(&metadata)).then_some(path)
}

#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_metadata: &fs::Metadata) -> bool {
    true
}

/// Every `relay` in `dirs`, classified against the bundled CLI.
pub fn find(dirs: &[PathBuf], bundled: Option<&Path>) -> Vec<Found> {
    dirs.iter()
        .map(|dir| dir.join("relay"))
        .filter_map(|path| classify(&path, bundled).map(|state| Found { path, state }))
        .collect()
}

/// What `path` is, or `None` when nothing is there (a dangling link counts as something).
pub fn classify(path: &Path, bundled: Option<&Path>) -> Option<CliState> {
    let metadata = fs::symlink_metadata(path).ok()?;
    let resolved = path.canonicalize().ok();
    if let (Some(resolved), Some(bundled)) = (&resolved, bundled)
        && resolved == bundled
    {
        return Some(CliState::Installed);
    }
    if resolved.as_deref().is_some_and(in_cellar) {
        return Some(CliState::Homebrew);
    }
    if metadata.file_type().is_symlink()
        && fs::read_link(path).is_ok_and(|target| is_app_sidecar(&target))
    {
        return Some(CliState::Stale);
    }
    Some(CliState::Other)
}

fn in_cellar(path: &Path) -> bool {
    path.components()
        .any(|component| component == Component::Normal("Cellar".as_ref()))
}

/// `…/<name>.app/Contents/MacOS/relay-cli`, the link target an earlier install wrote.
fn is_app_sidecar(target: &Path) -> bool {
    let mut parts = target.components().rev();
    parts.next() == Some(Component::Normal(SIDECAR_NAME.as_ref()))
        && parts.next() == Some(Component::Normal("MacOS".as_ref()))
        && parts.next() == Some(Component::Normal("Contents".as_ref()))
        && parts.next().is_some_and(|app| {
            Path::new(app.as_os_str())
                .extension()
                .is_some_and(|extension| extension == "app")
        })
}

/// The state shown to the user: this app's link first, then Homebrew (which makes the app stand
/// back), then a stale link, then anything else.
pub fn status(found: &[Found], link: &Path, bundled: bool) -> CliStatus {
    let pick = [
        CliState::Installed,
        CliState::Homebrew,
        CliState::Stale,
        CliState::Other,
    ]
    .iter()
    .find_map(|state| found.iter().find(|found| found.state == *state));
    CliStatus {
        state: pick.map_or(CliState::NotInstalled, |found| found.state),
        path: pick.map(|found| found.path.display().to_string()),
        link_path: link.display().to_string(),
        bundled,
    }
}

/// Install refuses when Homebrew provides `relay` (D14) and when `link` holds a `relay` the app
/// did not put there. Its own link and a stale one are replaced.
pub fn check_install(found: &[Found], link: &Path) -> Result<(), CommandError> {
    if let Some(brew) = found.iter().find(|found| found.state == CliState::Homebrew) {
        return Err(CommandError::new(
            "cli.homebrew",
            format!(
                "relay is installed with Homebrew at {}; nothing changed",
                brew.path.display()
            ),
        ));
    }
    match found.iter().find(|found| found.path == link) {
        Some(Found {
            state: CliState::Other,
            path,
        }) => Err(CommandError::new(
            "cli.conflict",
            format!(
                "{} is another relay, not this app's; nothing changed",
                path.display()
            ),
        )),
        _ => Ok(()),
    }
}

/// Uninstall removes `link` only when it points into this app bundle.
pub fn check_uninstall(found: &[Found], link: &Path) -> Result<(), CommandError> {
    if found
        .iter()
        .any(|found| found.path == link && found.state == CliState::Installed)
    {
        Ok(())
    } else {
        Err(CommandError::new(
            "cli.not_ours",
            format!(
                "{} is not a link to this app; nothing removed",
                link.display()
            ),
        ))
    }
}

/// A bundle macOS runs from a randomised read-only copy (App Translocation, for apps opened
/// straight from Downloads) or from a disk image disappears later; a link to it would break.
pub fn check_location(bundled: &Path) -> Result<(), CommandError> {
    let text = bundled.to_string_lossy();
    if text.contains("/AppTranslocation/") || text.starts_with("/Volumes/") {
        return Err(CommandError::new(
            "cli.move_app",
            "move relay to the Applications folder and open it from there first",
        ));
    }
    Ok(())
}

/// `s` as one POSIX shell word.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn utf8(path: &Path) -> Result<&str, CommandError> {
    path.to_str().ok_or_else(|| {
        CommandError::new(
            "cli.install_failed",
            format!("{} is not valid UTF-8", path.display()),
        )
    })
}

/// The command run with administrator rights when `/usr/local/bin` is not writable.
pub fn link_command(bundled: &Path, link: &Path) -> Result<String, CommandError> {
    let dir = link.parent().unwrap_or(Path::new("/"));
    Ok(format!(
        "/bin/mkdir -p {} && /bin/ln -sfn {} {}",
        shell_quote(utf8(dir)?),
        shell_quote(utf8(bundled)?),
        shell_quote(utf8(link)?)
    ))
}

/// Removes `link` only if it still points at `target`, so a link replaced since the check stays.
pub fn unlink_command(link: &Path, target: &Path) -> Result<String, CommandError> {
    let link = shell_quote(utf8(link)?);
    Ok(format!(
        "if [ \"$(/usr/bin/readlink {link})\" = {} ]; then /bin/rm -f {link}; fi",
        shell_quote(utf8(target)?)
    ))
}

/// Runs a shell command with administrator rights (the macOS authorization prompt).
pub type Elevate<'a> = &'a dyn Fn(&str) -> Result<(), CommandError>;

/// Links `link` to `bundled`; asks `elevate` only when the directory is not writable.
pub fn install(bundled: &Path, link: &Path, elevate: Elevate<'_>) -> Result<(), CommandError> {
    match link_directly(bundled, link) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            elevate(&link_command(bundled, link)?)
        }
        Err(error) => Err(failed(link, &error)),
    }
}

/// Replaces through a temporary link and a rename, so `link` is never missing in between.
fn link_directly(bundled: &Path, link: &Path) -> io::Result<()> {
    let dir = link.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(dir)?;
    let temporary = dir.join(format!(".relay-install-{}", std::process::id()));
    let _ = fs::remove_file(&temporary);
    symlink(bundled, &temporary)?;
    fs::rename(&temporary, link).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn symlink(_target: &Path, _link: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "links are only made on macOS and Linux",
    ))
}

/// Removes `link`, which [`check_uninstall`] confirmed as this app's.
pub fn uninstall(link: &Path, elevate: Elevate<'_>) -> Result<(), CommandError> {
    let target = fs::read_link(link).map_err(|error| failed(link, &error))?;
    match fs::remove_file(link) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            elevate(&unlink_command(link, &target)?)
        }
        Err(error) => Err(failed(link, &error)),
    }
}

fn failed(path: &Path, error: &io::Error) -> CommandError {
    CommandError::new("cli.install_failed", format!("{}: {error}", path.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    struct Setup {
        _dir: tempfile::TempDir,
        root: PathBuf,
        bundled: PathBuf,
    }

    /// A temporary root with `relay.app/Contents/MacOS/relay-cli` as the bundled CLI.
    fn setup() -> Setup {
        let dir = tempfile::tempdir().expect("temp");
        let root = dir.path().canonicalize().expect("canonical");
        let macos = root.join("relay.app/Contents/MacOS");
        fs::create_dir_all(&macos).expect("bundle");
        let bundled = macos.join(SIDECAR_NAME);
        fs::write(&bundled, "#!/bin/sh\n").expect("cli");
        fs::set_permissions(&bundled, fs::Permissions::from_mode(0o755)).expect("mode");
        fs::write(macos.join("relay-app"), "").expect("app");
        Setup {
            _dir: dir,
            root,
            bundled,
        }
    }

    fn mkdir(path: &Path) -> &Path {
        fs::create_dir_all(path).expect("dir");
        path
    }

    fn never(command: &str) -> Result<(), CommandError> {
        panic!("elevated unexpectedly: {command}")
    }

    #[test]
    fn the_bundled_cli_is_found_next_to_the_executable_unless_it_is_the_stub() {
        let s = setup();
        let exe = s.bundled.with_file_name("relay-app");
        assert_eq!(bundled_cli(&exe), Some(s.bundled.clone()));

        fs::write(&s.bundled, "").expect("stub");
        assert_eq!(bundled_cli(&exe), None);
        fs::write(&s.bundled, "#!/bin/sh\n").expect("cli");
        fs::set_permissions(&s.bundled, fs::Permissions::from_mode(0o644)).expect("mode");
        assert_eq!(bundled_cli(&exe), None);
    }

    #[test]
    fn links_are_classified_by_what_they_resolve_to() {
        let s = setup();
        let bin = mkdir(&s.root.join("bin")).to_path_buf();
        let cellar = mkdir(&s.root.join("homebrew/Cellar/relay/0.1.0/bin")).join("relay");
        fs::write(&cellar, "").expect("formula");
        let moved = s.root.join("Downloads/relay.app/Contents/MacOS/relay-cli");

        symlink(&s.bundled, bin.join("ours")).expect("link");
        symlink(&cellar, bin.join("brew")).expect("link");
        symlink(&moved, bin.join("stale")).expect("link");
        symlink(s.root.join("elsewhere/relay"), bin.join("dangling")).expect("link");
        fs::write(bin.join("plain"), "").expect("file");

        let bundled = Some(s.bundled.as_path());
        assert_eq!(
            classify(&bin.join("ours"), bundled),
            Some(CliState::Installed)
        );
        assert_eq!(
            classify(&bin.join("brew"), bundled),
            Some(CliState::Homebrew)
        );
        assert_eq!(classify(&bin.join("stale"), bundled), Some(CliState::Stale));
        assert_eq!(
            classify(&bin.join("dangling"), bundled),
            Some(CliState::Other)
        );
        assert_eq!(classify(&bin.join("plain"), bundled), Some(CliState::Other));
        assert_eq!(classify(&bin.join("missing"), bundled), None);
        // A build without the CLI cannot recognise its own link.
        assert_eq!(classify(&bin.join("ours"), None), Some(CliState::Stale));
    }

    #[test]
    fn status_prefers_this_app_then_homebrew_then_stale_then_other() {
        let found = |state, path: &str| Found {
            path: PathBuf::from(path),
            state,
        };
        let link = Path::new("/usr/local/bin/relay");
        let other = found(CliState::Other, "/u/.cargo/bin/relay");
        let brew = found(CliState::Homebrew, "/opt/homebrew/bin/relay");
        let ours = found(CliState::Installed, "/usr/local/bin/relay");

        let none = status(&[], link, true);
        let both = status(&[other.clone(), brew.clone()], link, true);
        let all = status(&[other, brew, ours], link, false);

        assert_eq!(none.state, CliState::NotInstalled);
        assert_eq!(none.path, None);
        assert_eq!(none.link_path, "/usr/local/bin/relay");
        assert_eq!(both.state, CliState::Homebrew);
        assert_eq!(both.path.as_deref(), Some("/opt/homebrew/bin/relay"));
        assert_eq!(all.state, CliState::Installed);
        assert!(!all.bundled);
    }

    #[test]
    fn install_refuses_homebrew_and_a_foreign_relay_at_the_link() {
        let link = Path::new("/usr/local/bin/relay");
        let at = |state, path: &str| {
            vec![Found {
                path: PathBuf::from(path),
                state,
            }]
        };

        let brew = check_install(&at(CliState::Homebrew, "/opt/homebrew/bin/relay"), link);
        let foreign = check_install(&at(CliState::Other, "/usr/local/bin/relay"), link);

        assert_eq!(brew.expect_err("brew").kind, "cli.homebrew");
        assert_eq!(foreign.expect_err("foreign").kind, "cli.conflict");
        assert!(check_install(&at(CliState::Other, "/u/.cargo/bin/relay"), link).is_ok());
        assert!(check_install(&at(CliState::Stale, "/usr/local/bin/relay"), link).is_ok());
        assert!(check_install(&at(CliState::Installed, "/usr/local/bin/relay"), link).is_ok());
        assert!(check_install(&[], link).is_ok());
    }

    #[test]
    fn uninstall_only_removes_this_apps_link() {
        let link = Path::new("/usr/local/bin/relay");
        let at = |state, path: &str| {
            vec![Found {
                path: PathBuf::from(path),
                state,
            }]
        };

        assert!(check_uninstall(&at(CliState::Installed, "/usr/local/bin/relay"), link).is_ok());
        for state in [CliState::Stale, CliState::Homebrew, CliState::Other] {
            let refused = check_uninstall(&at(state, "/usr/local/bin/relay"), link);
            assert_eq!(refused.expect_err("refused").kind, "cli.not_ours");
        }
        let elsewhere = check_uninstall(&at(CliState::Installed, "/opt/homebrew/bin/relay"), link);
        assert_eq!(elsewhere.expect_err("elsewhere").kind, "cli.not_ours");
        assert!(check_uninstall(&[], link).is_err());
    }

    #[test]
    fn translocated_and_disk_image_bundles_are_refused() {
        let translocated = Path::new(
            "/private/var/folders/x/T/AppTranslocation/ABC/d/relay.app/Contents/MacOS/relay-cli",
        );
        let image = Path::new("/Volumes/relay/relay.app/Contents/MacOS/relay-cli");
        let installed = Path::new("/Applications/relay.app/Contents/MacOS/relay-cli");

        assert_eq!(
            check_location(translocated).expect_err("moved").kind,
            "cli.move_app"
        );
        assert_eq!(
            check_location(image).expect_err("image").kind,
            "cli.move_app"
        );
        assert!(check_location(installed).is_ok());
    }

    #[test]
    fn shell_quoting_keeps_every_path_one_word() {
        assert_eq!(shell_quote("/a b/c"), "'/a b/c'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
        assert_eq!(shell_quote("$(rm -rf ~)`x`;\"\\"), "'$(rm -rf ~)`x`;\"\\'");

        let bundled = Path::new("/Applications/Bob's relay.app/Contents/MacOS/relay-cli");
        let command = link_command(bundled, Path::new("/usr/local/bin/relay")).expect("command");
        assert_eq!(
            command,
            r"/bin/mkdir -p '/usr/local/bin' && /bin/ln -sfn '/Applications/Bob'\''s relay.app/Contents/MacOS/relay-cli' '/usr/local/bin/relay'"
        );
        let unlink = unlink_command(Path::new("/usr/local/bin/relay"), bundled).expect("command");
        assert_eq!(
            unlink,
            r#"if [ "$(/usr/bin/readlink '/usr/local/bin/relay')" = '/Applications/Bob'\''s relay.app/Contents/MacOS/relay-cli' ]; then /bin/rm -f '/usr/local/bin/relay'; fi"#
        );
    }

    #[test]
    fn quoted_commands_survive_a_real_shell() {
        let s = setup();
        let odd = mkdir(&s.root.join("it's $(odd) `dir`")).join("relay");
        let command = link_command(&s.bundled, &odd).expect("command");

        let status = std::process::Command::new("/bin/sh")
            .args(["-c", &command])
            .status()
            .expect("sh");

        assert!(status.success());
        assert_eq!(fs::read_link(&odd).expect("link"), s.bundled);
        let unlink = unlink_command(&odd, &s.bundled).expect("command");
        let status = std::process::Command::new("/bin/sh")
            .args(["-c", &unlink])
            .status()
            .expect("sh");
        assert!(status.success());
        assert!(fs::symlink_metadata(&odd).is_err());
    }

    #[test]
    fn install_links_into_a_writable_folder_and_replaces_its_own_link() {
        let s = setup();
        let link = s.root.join("usr/local/bin/relay");

        install(&s.bundled, &link, &never).expect("installed");
        install(&s.bundled, &link, &never).expect("reinstalled");

        assert_eq!(fs::read_link(&link).expect("link"), s.bundled);
        let leftovers: Vec<_> = fs::read_dir(link.parent().expect("dir"))
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(leftovers, ["relay"]);
        let found = find(
            &[link.parent().expect("dir").to_path_buf()],
            Some(&s.bundled),
        );
        assert_eq!(found[0].state, CliState::Installed);

        uninstall(&link, &never).expect("removed");
        assert!(fs::symlink_metadata(&link).is_err());
    }

    #[test]
    fn a_read_only_folder_asks_for_administrator_rights_with_the_fixed_command() {
        let s = setup();
        let bin = mkdir(&s.root.join("bin")).to_path_buf();
        let link = bin.join("relay");
        symlink(&s.bundled, &link).expect("link");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).expect("read-only");
        let asked = RefCell::new(Vec::new());
        let elevate = |command: &str| {
            asked.borrow_mut().push(command.to_owned());
            Ok(())
        };

        let installed = install(&s.bundled, &link, &elevate);
        let removed = uninstall(&link, &elevate);
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("writable");

        installed.expect("installed");
        removed.expect("removed");
        assert_eq!(
            *asked.borrow(),
            [
                link_command(&s.bundled, &link).expect("command"),
                unlink_command(&link, &s.bundled).expect("command"),
            ]
        );
    }

    #[test]
    fn a_cancelled_prompt_is_passed_on() {
        let s = setup();
        let bin = mkdir(&s.root.join("bin")).to_path_buf();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).expect("read-only");
        let cancel = |_: &str| Err(CommandError::new("cli.cancelled", "cancelled"));

        let result = install(&s.bundled, &bin.join("relay"), &cancel);
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("writable");

        assert_eq!(result.expect_err("cancelled").kind, "cli.cancelled");
    }
}
