//! The folder a GUI window works on: which request and env files it contains,
//! an outline per file, watching for external changes and deciding what an
//! external change means for an open editor buffer.
//!
//! # Discovery
//!
//! [`scan`] lists `.http` and `.rest` files below the root, sorted by path.
//! Skipped are hidden entries (`.git`, `.ddev`, `.idea`), the folders in
//! [`IGNORED_DIRS`] (the same list `relay run <dir>` uses, see
//! [`is_ignored_name`]) and everything a `.gitignore` file ignores (concept
//! §6.7, "Huge repo"). Only `.gitignore` files count, also outside a Git
//! repository; `.git/info/exclude` and the global excludes file do not, so a
//! scan gives the same result on every machine. Symlinked files are listed,
//! symlinked folders are not followed, broken links are dropped.
//!
//! Env files are looked up in every folder the scan enters and listed even
//! when a `.gitignore` covers the file itself, because private env files
//! usually are. A private env file no `.gitignore` covers is reported
//! by [`WorkspaceScan::unprotected_private_env_files`] (§6.7, "Private env
//! file not gitignored").
//!
//! # Trust
//!
//! A file whose symlink resolves outside the root is flagged
//! [`HttpFile::outside_root`] (§12.1); the workspace never decides trust
//! itself. The caller passes trust into resolution as before.
//!
//! # Watching
//!
//! With the cargo feature `watch`, [`watch`] reports debounced changes below
//! the root, filtered by the same rules as [`scan`].

mod conflict;
mod discover;
mod ignore_rules;
mod outline;
#[cfg(feature = "watch")]
mod watch;

use std::path::PathBuf;

use serde::Serialize;

pub use conflict::{ContentHash, ExternalChange, external_change};
pub use discover::scan;
pub(crate) use discover::walker as spec_walker;
pub use ignore_rules::{IGNORED_DIRS, is_ignored_name};
pub use outline::{
    ByteSpan, FileOutline, OutlineDiagnostic, OutlineSeverity, RequestOutline, outline,
    read_outline,
};
#[cfg(feature = "watch")]
pub use watch::{WatchError, WatchEvent, Watcher, watch};

/// Result of [`scan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceScan {
    /// The canonical root.
    pub root: PathBuf,
    pub files: Vec<HttpFile>,
    pub env_files: Vec<EnvFile>,
}

impl WorkspaceScan {
    /// Private env files that no `.gitignore` covers, so a commit would publish them.
    #[must_use]
    pub fn unprotected_private_env_files(&self) -> Vec<PathBuf> {
        self.env_files
            .iter()
            .filter(|f| f.kind == EnvFileKind::Private && !f.gitignored)
            .map(|f| f.path.clone())
            .collect()
    }
}

/// A `.http` or `.rest` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpFile {
    /// Below the canonical root; a symlink keeps its own path, not its target.
    pub path: PathBuf,
    /// `path` relative to the root, for display.
    pub relative: PathBuf,
    /// No write permission (concept §6.7: lock icon, no form view).
    pub read_only: bool,
    /// A symlink that resolves outside the root (§12.1).
    pub outside_root: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvFileKind {
    Public,
    Private,
}

/// An `http-client.env.json` or `http-client.private.env.json` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvFile {
    pub path: PathBuf,
    pub relative: PathBuf,
    pub kind: EnvFileKind,
    /// Covered by a `.gitignore` file.
    pub gitignored: bool,
    pub outside_root: bool,
}
