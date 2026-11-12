use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ignore::{DirEntry, WalkBuilder};

use super::ignore_rules::{is_ignored_name, is_request_file};
use super::{EnvFile, EnvFileKind, HttpFile, WorkspaceScan};
use crate::env::{PRIVATE_FILE, PUBLIC_FILE};
use crate::paths::{PathError, canonical_or_same, trusted_path};

const ENV_FILES: [(&str, EnvFileKind); 2] = [
    (PUBLIC_FILE, EnvFileKind::Public),
    (PRIVATE_FILE, EnvFileKind::Private),
];

/// Lists request and env files below `root` (see module docs). Unreadable
/// folders are skipped, so the scan never fails.
#[must_use]
pub fn scan(root: &Path) -> WorkspaceScan {
    let root = canonical_or_same(root);
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    // Env files the walk yields are the ones no `.gitignore` covers.
    let mut not_ignored = HashSet::new();
    for entry in walker(&root).flatten() {
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.into_path();
        if file_type.is_dir() {
            dirs.push(path);
        } else if is_request_file(&path) && path.is_file() {
            files.push(http_file(&root, path));
        } else if is_env_file(&path) {
            not_ignored.insert(path);
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut env_files: Vec<_> = dirs
        .iter()
        .flat_map(|dir| ENV_FILES.map(|(name, kind)| (dir.join(name), kind)))
        .filter(|(path, _)| path.is_file())
        .map(|(path, kind)| env_file(&root, &not_ignored, path, kind))
        .collect();
    env_files.sort_by(|a, b| a.path.cmp(&b.path));
    WorkspaceScan {
        root,
        files,
        env_files,
    }
}

/// The walk every workspace listing shares: same skipped names, `.gitignore` only.
pub(crate) fn walker(root: &Path) -> ignore::Walk {
    WalkBuilder::new(root)
        .standard_filters(false)
        .git_ignore(true)
        .parents(true)
        .require_git(false)
        .filter_entry(|entry| entry.depth() == 0 || !is_skipped(entry))
        .build()
}

fn is_skipped(entry: &DirEntry) -> bool {
    is_ignored_name(&entry.file_name().to_string_lossy())
}

pub(super) fn is_env_file(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| ENV_FILES.iter().any(|(file, _)| name == *file))
}

fn http_file(root: &Path, path: PathBuf) -> HttpFile {
    HttpFile {
        relative: relative(root, &path),
        read_only: is_read_only(&path),
        outside_root: is_outside(root, &path),
        path,
    }
}

fn env_file(
    root: &Path,
    not_ignored: &HashSet<PathBuf>,
    path: PathBuf,
    kind: EnvFileKind,
) -> EnvFile {
    EnvFile {
        relative: relative(root, &path),
        kind,
        gitignored: !not_ignored.contains(&path),
        outside_root: is_outside(root, &path),
        path,
    }
}

fn relative(root: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(root).unwrap_or(path).to_path_buf()
}

/// Follows symlinks: what matters is whether the target can be written.
pub(super) fn is_read_only(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().readonly())
}

fn is_outside(root: &Path, path: &Path) -> bool {
    matches!(
        trusted_path(path, root, false),
        Err(PathError::OutsideWorkspace)
    )
}
