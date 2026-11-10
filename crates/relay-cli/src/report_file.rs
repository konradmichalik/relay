use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Writes `content` to `dir/name` without following symlinks a checked-out repository could
/// have planted at the report dir or the report file.
pub fn write(dir: &Path, name: &str, content: &str) -> io::Result<()> {
    refuse_symlinks(dir)?;
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    if let Err(error) = write_new(&temp, content) {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    // `rename` replaces a symlink at the target instead of writing through it.
    std::fs::rename(&temp, dir.join(name)).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// `create_new` refuses an existing entry, symlinks included.
fn write_new(path: &Path, content: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()
}

/// Every component of a relative dir may come from the repository. An absolute dir was typed by
/// the user, and its system ancestors can be symlinks (macOS `/tmp`), so only the dir is checked.
fn refuse_symlinks(dir: &Path) -> io::Result<()> {
    let checked: Vec<PathBuf> = if dir.is_relative() {
        dir.ancestors()
            .filter(|path| !path.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .collect()
    } else {
        vec![dir.to_path_buf()]
    };
    for path in checked {
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(io::Error::other(format!(
                    "{} is a symlink; refusing to write the report through it",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
