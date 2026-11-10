use std::path::{Path, PathBuf};

use super::RunError;
use crate::paths::canonical_or_same;
use crate::syntax::{ParsedFile, parse_file};

/// Folders never searched for request files.
const IGNORED_DIRS: &[&str] = &["node_modules", "vendor", "target", "var"];

/// Folders holding third-party packages, which get only their own package as trust root.
const PACKAGE_DIRS: &[&str] = &["node_modules", "vendor"];

/// Expands folders into the `.http` and `.rest` files below them, sorted by path;
/// files given directly are kept in the given order.
pub fn collect_http_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, RunError> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut found = Vec::new();
            walk(path, &mut found)?;
            found.sort();
            files.extend(found);
        } else {
            files.push(path.clone());
        }
    }
    Ok(files)
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), RunError> {
    let entries = std::fs::read_dir(dir).map_err(|source| RunError::Read {
        path: dir.to_path_buf(),
        source,
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_ref()) {
            continue;
        }
        // `DirEntry::file_type` does not follow symlinks, so a link to an ancestor cannot loop.
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk(&path, found)?;
        } else if is_request_file(&path) {
            found.push(path);
        }
    }
    Ok(())
}

fn is_request_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("http" | "rest")
    )
}

pub(super) fn read_and_parse(path: &Path) -> Result<ParsedFile, RunError> {
    let text = std::fs::read_to_string(path).map_err(|source| RunError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(parse_file(path, &text))
}

/// Path shown in ids and reports: relative to the workspace when possible.
pub(super) fn relative(path: &Path, root: &Path) -> String {
    let absolute = canonical_or_same(path);
    let root = canonical_or_same(root);
    absolute
        .strip_prefix(&root)
        .unwrap_or(&absolute)
        .display()
        .to_string()
}

/// Trust root of one `.http` file (concept §8.2.1, §12.1): the nearest folder
/// containing `.git`, else the file's folder. Below `vendor` or `node_modules`
/// it narrows to the package folder under the last such component, so a
/// vendored file cannot read the project around it.
#[must_use]
pub fn trust_root(file: &Path) -> PathBuf {
    let file = canonical_or_same(file);
    let dir = file
        .parent()
        .map_or_else(|| file.clone(), Path::to_path_buf);
    let repo = dir
        .ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .map_or_else(|| dir.clone(), Path::to_path_buf);
    let below: Vec<_> = dir
        .strip_prefix(&repo)
        .map(|rest| rest.components().collect())
        .unwrap_or_default();
    let Some(last) = below
        .iter()
        .rposition(|c| PACKAGE_DIRS.iter().any(|name| c.as_os_str() == *name))
    else {
        return repo;
    };
    let keep = (last + 2).min(below.len());
    below[..keep]
        .iter()
        .fold(repo, |root, component| root.join(component))
}
