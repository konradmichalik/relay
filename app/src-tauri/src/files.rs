//! Reading, saving and comparing editor files against the disk (concept §6.3, "External
//! changes"), and what the sidebar shows of a workspace.

use std::fs::OpenOptions;
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};

use relay_core::env::{EnvFiles, load_env};
use relay_core::paths::{PathError, canonical_or_same, replace_file, trusted_path};
use relay_core::runner::{ProductionPattern, trust_root};
use relay_core::workspace::{ContentHash, EnvFileKind, ExternalChange, WorkspaceScan};

use crate::dto::{CommandError, EnvFile, Environment, OpenedFile, ReferencedFile, SaveResult};

/// A referenced file is shown up to this many bytes.
pub const REFERENCED_LIMIT: usize = 1024 * 1024;

pub fn hash(bytes: &[u8]) -> String {
    ContentHash::of(bytes).to_hex()
}

pub fn read(path: &Path) -> io::Result<OpenedFile> {
    let text = std::fs::read_to_string(path)?;
    Ok(OpenedFile {
        path: path.display().to_string(),
        hash: hash(text.as_bytes()),
        text,
    })
}

/// Writes `text` unless the disk changed since the editor loaded `base_hash`. A missing file is
/// written, so saving recreates a file removed outside the app. The target of a symlink is
/// written, not the link replaced, as in every editor.
pub fn save(path: &Path, text: &str, base_hash: &str) -> io::Result<SaveResult> {
    let target = canonical_or_same(path);
    match std::fs::read(&target) {
        Ok(disk) if hash(&disk) != base_hash => {
            return Ok(SaveResult::Conflict {
                saved: false,
                conflict: true,
                disk_hash: hash(&disk),
                disk_text: String::from_utf8_lossy(&disk).into_owned(),
            });
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let (dir, name) = split(&target)?;
    replace_file(dir, name, text.as_bytes())?;
    Ok(SaveResult::Saved {
        saved: true,
        hash: hash(text.as_bytes()),
    })
}

/// The text of the file `reference` names in `http_file` (`> checks.js`, `< ./body.json`), for
/// reading only. The path is resolved like a send resolves it: relative to the `.http` file and
/// inside its trust root unless the folder is `trusted`, so the view shows exactly the files a
/// send would read and no others. A path with `{{variables}}` depends on the environment and is
/// not looked up.
pub fn referenced(
    http_file: &Path,
    reference: &str,
    trusted: bool,
) -> Result<ReferencedFile, CommandError> {
    let reference = reference.trim();
    if reference.is_empty() || reference.contains("{{") {
        return Err(CommandError::new(
            "usage.variable_path",
            format!("{reference} depends on variables; it is resolved when the request is sent"),
        ));
    }
    let dir = http_file.parent().unwrap_or(Path::new(""));
    let path =
        trusted_path(&dir.join(reference), &trust_root(http_file), trusted).map_err(|error| {
            match error {
                PathError::Missing(_) => CommandError::new(
                    "resolve.missing_file",
                    format!("{reference} does not exist"),
                ),
                PathError::OutsideWorkspace => CommandError::new(
                    "resolve.path_outside_workspace",
                    format!("{reference} is outside the workspace; trust the folder to read it"),
                ),
            }
        })?;
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| {
            file.take(REFERENCED_LIMIT as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|error| CommandError::io(&path, &error))?;
    let truncated = bytes.len() > REFERENCED_LIMIT;
    bytes.truncate(REFERENCED_LIMIT);
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        // A cut can split the last character; anything else is not text.
        Err(error) if truncated && error.utf8_error().error_len().is_none() => {
            let end = error.utf8_error().valid_up_to();
            String::from_utf8_lossy(&error.as_bytes()[..end]).into_owned()
        }
        Err(_) => {
            return Err(CommandError::new(
                "usage.not_text",
                format!("{reference} is not a text file"),
            ));
        }
    };
    Ok(ReferencedFile {
        path: path.display().to_string(),
        text,
        truncated,
    })
}

fn split(path: &Path) -> io::Result<(&Path, &str)> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "not a file path");
    let dir = path.parent().ok_or_else(invalid)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(invalid)?;
    Ok((dir, name))
}

/// Creates the empty request file `relative` below `root`, with missing folders. Only `.http`
/// and `.rest` names, never outside the root (no `..`, no absolute path, no symlinked folder
/// leading out), never over an existing file.
pub fn create(root: &Path, relative: &str) -> Result<PathBuf, CommandError> {
    let name = Path::new(relative);
    if !matches!(
        name.extension().and_then(|e| e.to_str()),
        Some("http" | "rest")
    ) {
        return Err(CommandError::new(
            "usage.invalid_file_name",
            format!("{relative} is not a .http or .rest file"),
        ));
    }
    let outside = || {
        CommandError::new(
            "resolve.path_outside_workspace",
            format!("{relative} is outside the open folder"),
        )
    };
    if !name
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(outside());
    }
    let path = root.join(name);
    let dir = path.parent().unwrap_or(root);
    let existing = dir.ancestors().find(|d| d.exists()).unwrap_or(root);
    if !canonical_or_same(existing).starts_with(canonical_or_same(root)) {
        return Err(outside());
    }
    let unwritable = |error: io::Error| {
        CommandError::new("usage.unwritable_file", format!("{relative}: {error}"))
    };
    std::fs::create_dir_all(dir).map_err(unwritable)?;
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(_) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(CommandError::new(
            "usage.file_exists",
            format!("{relative} already exists"),
        )),
        Err(error) => Err(unwritable(error)),
    }
}

/// Same rule as `relay_core::workspace::external_change`, with the hash the view holds as hex.
pub fn external_change(base_hash: &str, dirty: bool, path: &Path) -> io::Result<ExternalChange> {
    let disk = std::fs::read(path)?;
    Ok(if hash(&disk) == base_hash {
        ExternalChange::Unchanged
    } else if dirty {
        ExternalChange::Conflict
    } else {
        ExternalChange::ReloadSilently
    })
}

/// Every env file below the root, sorted by path, for the sidebar. A symlink that leaves the root
/// is left out, like in [`environments`].
pub fn env_files(scan: &WorkspaceScan) -> Vec<EnvFile> {
    let mut files: Vec<EnvFile> = scan
        .env_files
        .iter()
        .filter(|file| !file.outside_root)
        .map(|file| EnvFile {
            path: file.path.display().to_string(),
            relative: file.relative.display().to_string().replace('\\', "/"),
            kind: file.kind,
            gitignored: file.gitignored,
        })
        .collect();
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    files
}

/// Environment names from every env file of the scan, sorted; `$shared` and other `$` keys are
/// not environments. An unreadable env file contributes nothing: sending reports it.
pub fn environments(scan: &WorkspaceScan, pattern: &ProductionPattern) -> Vec<Environment> {
    let mut names: Vec<String> = scan
        .env_files
        .iter()
        .filter(|file| !file.outside_root)
        .filter_map(|file| {
            let path = Some(file.path.clone());
            let files = match file.kind {
                EnvFileKind::Public => EnvFiles {
                    public: path,
                    ..EnvFiles::default()
                },
                EnvFileKind::Private => EnvFiles {
                    private: path,
                    ..EnvFiles::default()
                },
            };
            load_env(&files, None).ok()
        })
        .flat_map(|set| set.available)
        .filter(|name| !name.starts_with('$'))
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| Environment {
            production: pattern.matches(&name),
            name,
        })
        .collect()
}

pub fn display(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| p.display().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use relay_core::workspace::scan;

    #[test]
    fn saving_over_an_unchanged_file_writes_and_returns_the_new_hash() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("a.http");
        std::fs::write(&path, "GET http://h/old\n").expect("write");
        let opened = read(&path).expect("read");

        let result = save(&path, "GET http://h/new\n", &opened.hash).expect("save");

        assert_eq!(
            result,
            SaveResult::Saved {
                saved: true,
                hash: hash(b"GET http://h/new\n")
            }
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "GET http://h/new\n"
        );
    }

    #[test]
    fn saving_over_an_external_change_reports_a_conflict_and_keeps_the_disk() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("a.http");
        std::fs::write(&path, "GET http://h/old\n").expect("write");
        let opened = read(&path).expect("read");
        std::fs::write(&path, "GET http://h/theirs\n").expect("write");

        let result = save(&path, "GET http://h/mine\n", &opened.hash).expect("save");

        assert_eq!(
            result,
            SaveResult::Conflict {
                saved: false,
                conflict: true,
                disk_text: "GET http://h/theirs\n".to_owned(),
                disk_hash: hash(b"GET http://h/theirs\n"),
            }
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "GET http://h/theirs\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn saving_a_symlink_writes_its_target() {
        let temp = tempfile::tempdir().expect("tempdir");
        let target = temp.path().join("real.http");
        let link = temp.path().join("link.http");
        std::fs::write(&target, "old\n").expect("write");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");

        save(&link, "new\n", &hash(b"old\n")).expect("save");

        assert!(
            std::fs::symlink_metadata(&link)
                .expect("meta")
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&target).expect("read"), "new\n");
    }

    #[cfg(unix)]
    #[test]
    fn new_files_are_created_inside_the_root_only() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().canonicalize().expect("root");
        let outside = tempfile::tempdir().expect("outside");
        std::os::unix::fs::symlink(outside.path(), root.join("link")).expect("symlink");
        let kind = |relative: &str| create(&root, relative).expect_err(relative).kind;

        let created = create(&root, "api/new/books.http").expect("created");

        assert_eq!(created, root.join("api/new/books.http"));
        assert_eq!(std::fs::read_to_string(&created).expect("read"), "");
        assert!(create(&root, "./other.rest").is_ok());
        assert_eq!(kind("api/new/books.http"), "usage.file_exists");
        assert_eq!(kind("notes.txt"), "usage.invalid_file_name");
        assert_eq!(kind(""), "usage.invalid_file_name");
        assert_eq!(kind("../escape.http"), "resolve.path_outside_workspace");
        assert_eq!(
            kind("a/../../escape.http"),
            "resolve.path_outside_workspace"
        );
        assert_eq!(kind("/tmp/abs.http"), "resolve.path_outside_workspace");
        assert_eq!(kind("link/escape.http"), "resolve.path_outside_workspace");
        assert_eq!(
            kind("link/deeper/escape.http"),
            "resolve.path_outside_workspace"
        );
        assert!(!outside.path().join("deeper").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_referenced_file_is_read_like_a_send_reads_it() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().canonicalize().expect("root").join("repo");
        std::fs::create_dir_all(root.join(".git")).expect("repository");
        std::fs::create_dir_all(root.join("api/checks")).expect("dirs");
        let http = root.join("api/books.http");
        std::fs::write(&http, "GET http://h\n\n> checks/list.js\n").expect("http");
        std::fs::write(
            root.join("api/checks/list.js"),
            "client.test('ok', () => {});\n",
        )
        .expect("handler");
        std::fs::write(root.join("shared.js"), "// shared\n").expect("shared");
        std::fs::write(
            root.parent().expect("parent").join("outside.js"),
            "// outside\n",
        )
        .expect("outside");
        std::fs::write(root.join("api/logo.png"), [0x89, b'P', b'N', b'G', 0xff]).expect("png");
        let kind = |reference: &str| {
            referenced(&http, reference, false)
                .expect_err(reference)
                .kind
        };

        let shown = referenced(&http, "checks/list.js", false).expect("shown");

        assert_eq!(shown.text, "client.test('ok', () => {});\n");
        assert_eq!(
            shown.path,
            root.join("api/checks/list.js").display().to_string()
        );
        assert!(!shown.truncated);
        // Up to the repository, as a send: the trust root is the folder with `.git`.
        assert_eq!(
            referenced(&http, "../shared.js", false)
                .expect("shared")
                .text,
            "// shared\n"
        );
        assert_eq!(kind("../../outside.js"), "resolve.path_outside_workspace");
        assert_eq!(
            referenced(&http, "../../outside.js", true)
                .expect("trusted")
                .text,
            "// outside\n"
        );
        assert_eq!(kind("checks/gone.js"), "resolve.missing_file");
        assert_eq!(kind("{{dir}}/list.js"), "usage.variable_path");
        assert_eq!(kind("logo.png"), "usage.not_text");
    }

    #[test]
    fn a_long_referenced_file_is_cut_on_a_character() {
        let temp = tempfile::tempdir().expect("tempdir");
        let http = temp.path().join("a.http");
        std::fs::write(&http, "").expect("http");
        let mut text = "a".repeat(REFERENCED_LIMIT - 1);
        text.push_str("éé");
        std::fs::write(temp.path().join("big.js"), &text).expect("big");

        let shown = referenced(&http, "big.js", false).expect("shown");

        assert!(shown.truncated);
        assert_eq!(shown.text.len(), REFERENCED_LIMIT - 1);
    }

    #[test]
    fn external_changes_follow_the_dirty_flag() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("a.http");
        std::fs::write(&path, "one\n").expect("write");
        let loaded = hash(b"one\n");
        assert_eq!(
            external_change(&loaded, true, &path).expect("check"),
            ExternalChange::Unchanged
        );
        std::fs::write(&path, "two\n").expect("write");
        assert_eq!(
            external_change(&loaded, false, &path).expect("check"),
            ExternalChange::ReloadSilently
        );
        assert_eq!(
            external_change(&loaded, true, &path).expect("check"),
            ExternalChange::Conflict
        );
    }

    #[test]
    fn environments_come_from_all_env_files_with_production_marked() {
        let temp = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            temp.path().join("http-client.env.json"),
            r#"{"local": {}, "production": {}, "$shared": {}}"#,
        )
        .expect("write");
        std::fs::create_dir(temp.path().join("sub")).expect("mkdir");
        std::fs::write(
            temp.path().join("sub/http-client.private.env.json"),
            r#"{"staging": {}, "local": {}}"#,
        )
        .expect("write");

        let envs = environments(&scan(temp.path()), &ProductionPattern::default());

        let names: Vec<_> = envs
            .iter()
            .map(|e| (e.name.as_str(), e.production))
            .collect();
        assert_eq!(
            names,
            [("local", false), ("production", true), ("staging", false)]
        );
    }

    #[test]
    fn env_files_list_every_file_with_its_kind_and_whether_git_ignores_it() {
        let temp = tempfile::tempdir().expect("tempdir");
        std::fs::write(temp.path().join(".gitignore"), "*.private.env.json\n").expect("write");
        std::fs::write(temp.path().join("http-client.env.json"), "{}").expect("write");
        std::fs::write(temp.path().join("http-client.private.env.json"), "{}").expect("write");
        std::fs::create_dir(temp.path().join("api")).expect("mkdir");
        std::fs::write(temp.path().join("api/http-client.private.env.json"), "{}").expect("write");

        let listed = env_files(&scan(temp.path()));

        let shown: Vec<_> = listed
            .iter()
            .map(|file| (file.relative.as_str(), file.kind, file.gitignored))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "api/http-client.private.env.json",
                    EnvFileKind::Private,
                    true
                ),
                ("http-client.env.json", EnvFileKind::Public, false),
                ("http-client.private.env.json", EnvFileKind::Private, true),
            ]
        );
    }
}
