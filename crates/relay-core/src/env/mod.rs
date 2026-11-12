//! Environment files: `http-client.env.json` (public) and
//! `http-client.private.env.json` (private).
//!
//! # Lookup
//!
//! [`EnvFiles::discover`] checks the `.http` file's directory, then each
//! parent directory up to and including the workspace root; the nearest file
//! of each kind wins, and the two kinds are found independently. A `.http`
//! file outside the workspace root only gets the files next to it. The IDE
//! also searches "elsewhere in the project"; relay does not implement that
//! step. A discovered file that resolves outside the workspace root (a
//! symlink) makes loading fail; explicit paths are not checked. `ijhttp`
//! 2025.2 does no lookup at all: it refuses `--env` without
//! `--env-file`/`--private-env-file`. Explicit paths
//! ([`EnvFiles::locate`]) override the lookup per file.
//!
//! # Selection and override (observed with `ijhttp` 2025.2)
//!
//! - Without a selected environment no file values apply.
//! - A private value replaces the public value of the same top-level name
//!   wholesale; nested objects are not merged.
//! - `$shared` is not special: it is an environment like any other.

mod error;
mod lines;
mod load;
mod write;

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

pub use error::EnvError;
pub use lines::{EnvLines, key_lines};
pub use load::load_env;
pub(crate) use load::{PRIVATE_FILE, PUBLIC_FILE};
pub use write::{SaveError, private_env_target, save_private_value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Visibility {
    Public,
    Private,
}

/// Where an environment value came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueSource {
    pub file: PathBuf,
    pub environment: String,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvVariable {
    pub value: Value,
    pub source: ValueSource,
}

/// An entry of a `Security.Auth` block, used by [`crate::auth`]. Both files
/// are read; an id in the private file wins over the same id in the public one.
#[derive(Debug, Clone, PartialEq)]
pub struct AuthConfig {
    pub id: String,
    /// The `Type` field, e.g. `OAuth2` or `Mock`.
    pub auth_type: Option<String>,
    pub raw: Value,
    pub source: ValueSource,
}

/// The env files to load. `None` means there is no file of that kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvFiles {
    pub public: Option<PathBuf>,
    pub private: Option<PathBuf>,
    /// Discovered files that resolve outside the workspace root; [`load_env`] refuses them.
    pub outside_workspace: Vec<PathBuf>,
}

/// Values of the selected environment, public and private kept apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnvSet {
    pub selected: Option<String>,
    /// Environment names from both files, sorted and deduplicated.
    pub available: Vec<String>,
    pub public: BTreeMap<String, EnvVariable>,
    pub private: BTreeMap<String, EnvVariable>,
    pub auth: Vec<AuthConfig>,
}

impl EnvSet {
    /// The effective value of a top-level name: private wins over public.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&EnvVariable> {
        self.private.get(name).or_else(|| self.public.get(name))
    }
}
