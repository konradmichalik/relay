use std::path::Path;

/// Folders never searched for request files, by `relay run <dir>` and the
/// workspace alike. `var` covers `var/cache` from concept §6.7; hidden
/// folders such as `.git` and `.ddev` are skipped by [`is_ignored_name`].
pub const IGNORED_DIRS: &[&str] = &["node_modules", "vendor", "target", "var"];

/// Whether an entry with this file name is skipped: hidden, or in [`IGNORED_DIRS`].
#[must_use]
pub fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.') || IGNORED_DIRS.contains(&name)
}

pub(super) fn is_request_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("http" | "rest")
    )
}
