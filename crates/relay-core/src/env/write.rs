//! Writes one value into a private env file, for the app's missing-variable action
//! (concept §6.7). Other environments and keys keep their order and values.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{EnvError, EnvFiles, PRIVATE_FILE};
use crate::paths::replace_private_file;

/// The private env file a value for `http_path` belongs in: the private file the lookup finds
/// for it (so the next send reads the value), else one next to the nearest public env file,
/// else one in `fallback_dir`. The lookup is the one a send uses, up to the file's trust root.
#[must_use]
pub fn private_env_target(http_path: &Path, fallback_dir: &Path) -> PathBuf {
    let root = crate::runner::trust_root(http_path);
    let dir = http_path.parent().unwrap_or(&root);
    let found = EnvFiles::discover(dir, &root);
    found
        .private
        .or_else(|| {
            found
                .public
                .as_deref()
                .and_then(Path::parent)
                .map(|dir| dir.join(PRIVATE_FILE))
        })
        .unwrap_or_else(|| fallback_dir.join(PRIVATE_FILE))
}

/// Why a value was not written. Messages never contain the value.
#[derive(Debug)]
pub enum SaveError {
    /// Empty, or containing `{` or `}`, which `{{name}}` could not reference.
    InvalidName(String),
    Invalid(EnvError),
    Io {
        path: PathBuf,
        source: io::Error,
    },
}

impl SaveError {
    /// Stable code, as in `docs/ipc.md`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::InvalidName(_) => "usage.invalid_variable_name",
            Self::Invalid(error) => error.kind().code(),
            Self::Io { .. } => "usage.unwritable_file",
        }
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName(message) => f.write_str(message),
            Self::Invalid(error) => write!(f, "{error}"),
            Self::Io { path, source } => write!(f, "cannot write {}: {source}", path.display()),
        }
    }
}

impl std::error::Error for SaveError {}

/// Sets `name` to `value` in `environment` of the private env file `file`, creating the file
/// or the environment when missing. Written as 2-space JSON with a trailing newline, through a
/// temporary file and a rename.
pub fn save_private_value(
    file: &Path,
    environment: &str,
    name: &str,
    value: &str,
) -> Result<(), SaveError> {
    check_name("variable", name)?;
    check_name("environment", environment)?;
    let mut root = read_object(file)?;
    let entry = root
        .entry(environment.to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(values) = entry else {
        return Err(invalid(
            file,
            format!("environment `{environment}` is not an object"),
        ));
    };
    values.insert(name.to_owned(), Value::String(value.to_owned()));
    let mut text = serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|error| invalid(file, error.to_string()))?;
    text.push('\n');
    let io_error = |source| SaveError::Io {
        path: file.to_path_buf(),
        source,
    };
    let dir = file.parent().unwrap_or(Path::new("."));
    let file_name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io_error(io::Error::other("not a file name")))?;
    replace_private_file(dir, file_name, text.as_bytes())
        .map(|_| ())
        .map_err(io_error)
}

fn check_name(what: &str, name: &str) -> Result<(), SaveError> {
    if name.trim().is_empty() {
        return Err(SaveError::InvalidName(format!("the {what} name is empty")));
    }
    if name.contains(['{', '}']) {
        return Err(SaveError::InvalidName(format!(
            "the {what} name `{name}` contains `{{` or `}}`"
        )));
    }
    Ok(())
}

/// The file's top-level object; empty when the file does not exist yet.
fn read_object(file: &Path) -> Result<Map<String, Value>, SaveError> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(source) => {
            return Err(SaveError::Io {
                path: file.to_path_buf(),
                source,
            });
        }
    };
    // serde_json's messages quote no input, so a broken file's values stay out of the error.
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(invalid(file, "not a JSON object".to_owned())),
        Err(error) => Err(invalid(file, error.to_string())),
    }
}

fn invalid(file: &Path, message: String) -> SaveError {
    SaveError::Invalid(EnvError::InvalidFile {
        path: file.to_path_buf(),
        message,
    })
}
