//! The bundled example workspace (`resources/example`, concept §6.7 empty state): synthetic
//! requests against httpbin.org, copied into the app data folder once so the user can edit
//! them; later calls keep those edits.

use std::io;
use std::path::{Path, PathBuf};

/// Folder name below the app data folder.
pub const FOLDER: &str = "example";

/// `<data_dir>/example`, copied from `bundled` when it does not exist yet. The copy goes to a
/// temporary sibling first and is renamed into place, so a failed copy leaves nothing behind.
pub fn ensure(bundled: &Path, data_dir: &Path) -> io::Result<PathBuf> {
    let target = data_dir.join(FOLDER);
    if target.exists() {
        return Ok(target);
    }
    std::fs::create_dir_all(data_dir)?;
    let temp = data_dir.join(format!(".{FOLDER}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    let copied = copy_dir(bundled, &temp).and_then(|()| std::fs::rename(&temp, &target));
    if let Err(error) = copied {
        let _ = std::fs::remove_dir_all(&temp);
        // Another window may have finished the same copy in the meantime.
        return if target.exists() {
            Ok(target)
        } else {
            Err(error)
        };
    }
    Ok(target)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let destination = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &destination)?;
        } else {
            std::fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/example")
    }

    #[test]
    fn the_example_is_copied_once_and_user_edits_survive() {
        let data = tempfile::tempdir().expect("data");

        let first = ensure(&bundled(), data.path()).expect("copied");
        std::fs::write(first.join("get.http"), "GET http://edited\n").expect("edit");
        let second = ensure(&bundled(), data.path()).expect("kept");

        assert_eq!(first, data.path().join("example"));
        assert_eq!(second, first);
        assert_eq!(
            std::fs::read_to_string(second.join("get.http")).expect("read"),
            "GET http://edited\n"
        );
        assert!(second.join("http-client.env.json").is_file());
    }

    #[test]
    fn the_bundled_requests_parse_cleanly_and_ship_no_private_env_file() {
        let mut requests = 0;
        for entry in std::fs::read_dir(bundled()).expect("bundled") {
            let path = entry.expect("entry").path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            assert_ne!(name, "http-client.private.env.json");
            if path.extension().is_some_and(|ext| ext == "http") {
                let text = std::fs::read_to_string(&path).expect("read");
                let outline = relay_core::workspace::outline(&path, &text);
                assert_eq!(outline.diagnostic_count, 0, "{}", path.display());
                assert!(text.contains("{{baseUrl}}"), "{}", path.display());
                requests += outline.request_count;
            }
        }
        assert_eq!(requests, 3);
    }
}
