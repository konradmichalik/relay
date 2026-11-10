//! Path checks shared by every place that reads a file named in a `.http` or env file.

use std::path::{Path, PathBuf};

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
