//! Path checks shared by every place that reads a file named in a `.http` or env file, and the
//! symlink-safe write used by every place that writes one.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The canonical path, or the path itself when it cannot be canonicalized (e.g. it does not exist).
#[must_use]
pub fn canonical_or_same(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Why a file named by an untrusted input may not be read.
#[derive(Debug)]
pub enum PathError {
    Missing(std::io::Error),
    OutsideWorkspace,
}

/// Resolves symlinks and checks the result against the workspace root (concept §12.1).
pub fn trusted_path(path: &Path, root: &Path, allow_outside: bool) -> Result<PathBuf, PathError> {
    let canonical = path.canonicalize().map_err(PathError::Missing)?;
    if allow_outside || canonical.starts_with(canonical_or_same(root)) {
        Ok(canonical)
    } else {
        Err(PathError::OutsideWorkspace)
    }
}

/// Writes `bytes` to `dir/name` through a temporary file and a rename, so a symlink at the
/// target is replaced, never written through, and readers never see a partial file. A file that
/// already exists keeps its permissions.
pub fn replace_file(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    replace(dir, name, bytes, false)
}

/// [`replace_file`] for files that hold secrets: a new file is readable by its owner only.
pub fn replace_private_file(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    replace(dir, name, bytes, true)
}

fn replace(dir: &Path, name: &str, bytes: &[u8], private: bool) -> std::io::Result<PathBuf> {
    let temp = temp_path(dir, name);
    let path = dir.join(name);
    // The metadata of the entry itself: a symlink is replaced, so it passes nothing on.
    let permissions = std::fs::symlink_metadata(&path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|metadata| metadata.permissions());
    // Owner only from the first byte when the file is private or the target exists: its mode may be
    // stricter than the default, and is put on the temporary file afterwards.
    create(&temp, bytes, private || permissions.is_some())
        .and_then(|()| match permissions {
            Some(permissions) => std::fs::set_permissions(&temp, permissions),
            None => Ok(()),
        })
        .and_then(|()| std::fs::rename(&temp, &path))
        .map(|()| path)
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
}

/// A hidden sibling name unique per process and call, so concurrent writers never share one.
pub(crate) fn temp_path(dir: &Path, name: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

/// `create_new` refuses an existing entry, symlinks included.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    create(path, bytes, false)
}

fn create(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
