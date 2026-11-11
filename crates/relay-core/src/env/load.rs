use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::paths::{PathError, canonical_or_same, trusted_path};

use super::{AuthConfig, EnvError, EnvFiles, EnvSet, EnvVariable, ValueSource, Visibility};

pub(crate) const PUBLIC_FILE: &str = "http-client.env.json";
pub(crate) const PRIVATE_FILE: &str = "http-client.private.env.json";

type Environments = Map<String, Value>;

impl EnvFiles {
    /// Nearest env files from `http_dir` up to `workspace_root` (see module docs).
    #[must_use]
    pub fn discover(http_dir: &Path, workspace_root: &Path) -> Self {
        Self::locate(http_dir, workspace_root, None, None)
    }

    /// Like [`discover`](Self::discover), with explicit paths taking precedence.
    #[must_use]
    pub fn locate(
        http_dir: &Path,
        workspace_root: &Path,
        public: Option<PathBuf>,
        private: Option<PathBuf>,
    ) -> Self {
        let dirs = search_dirs(http_dir, workspace_root);
        let pick = |explicit: Option<PathBuf>, name: &str| match explicit {
            Some(path) => Ok(Some(path)),
            None => nearest(&dirs, workspace_root, name),
        };
        let found = [pick(public, PUBLIC_FILE), pick(private, PRIVATE_FILE)];
        let outside_workspace = found
            .iter()
            .filter_map(|f| f.as_ref().err().cloned())
            .collect();
        let [public, private] = found.map(Result::unwrap_or_default);
        Self {
            public,
            private,
            outside_workspace,
        }
    }
}

/// The canonical `http_dir` and its ancestors up to the canonical root, or
/// only `http_dir` when it lies outside the workspace.
fn search_dirs(http_dir: &Path, workspace_root: &Path) -> Vec<PathBuf> {
    let root = canonical_or_same(workspace_root);
    let start = canonical_or_same(http_dir);
    if !start.starts_with(&root) {
        return vec![http_dir.to_path_buf()];
    }
    start
        .ancestors()
        .take_while(|ancestor| ancestor.starts_with(&root))
        .map(Path::to_path_buf)
        .collect()
}

/// The nearest file named `name`, or `Err` with its path when it resolves
/// outside the workspace (a committed symlink must not leak another project's secrets).
fn nearest(dirs: &[PathBuf], root: &Path, name: &str) -> Result<Option<PathBuf>, PathBuf> {
    let Some(path) = dirs.iter().map(|dir| dir.join(name)).find(|p| p.is_file()) else {
        return Ok(None);
    };
    match trusted_path(&path, root, false) {
        Err(PathError::OutsideWorkspace) => Err(path),
        Ok(_) | Err(PathError::Missing(_)) => Ok(Some(path)),
    }
}

/// Reads the files and selects `environment`. Without a selection no values
/// apply, but [`EnvSet::available`] is still filled.
///
/// # Errors
///
/// A file that is missing, unreadable or not an object of objects, a
/// discovered file outside the workspace, or an environment that neither
/// file defines.
pub fn load_env(files: &EnvFiles, environment: Option<&str>) -> Result<EnvSet, EnvError> {
    if let Some(path) = files.outside_workspace.first() {
        return Err(EnvError::OutsideWorkspace { path: path.clone() });
    }
    let public = read_optional(files.public.as_deref())?;
    let private = read_optional(files.private.as_deref())?;
    let mut available: Vec<String> = public
        .iter()
        .chain(private.iter())
        .flat_map(|(_, envs)| envs.keys().cloned())
        .collect();
    available.sort();
    available.dedup();
    let mut set = EnvSet {
        available,
        ..EnvSet::default()
    };
    let Some(name) = environment else {
        return Ok(set);
    };
    if !set.available.iter().any(|n| n == name) {
        return Err(EnvError::UnknownEnvironment {
            name: name.to_owned(),
            available: set.available,
        });
    }
    set.selected = Some(name.to_owned());
    for (file, visibility) in [
        (&public, Visibility::Public),
        (&private, Visibility::Private),
    ] {
        if let Some((path, envs)) = file {
            fill(&mut set, path, envs, name, visibility);
        }
    }
    Ok(set)
}

fn read_optional(path: Option<&Path>) -> Result<Option<(PathBuf, Environments)>, EnvError> {
    path.map(|p| read_file(p).map(|envs| (p.to_path_buf(), envs)))
        .transpose()
}

fn read_file(path: &Path) -> Result<Environments, EnvError> {
    let invalid = |message: String| EnvError::InvalidFile {
        path: path.to_path_buf(),
        message,
    };
    let text = fs::read_to_string(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => EnvError::MissingFile {
            path: path.to_path_buf(),
        },
        _ => invalid(err.to_string()),
    })?;
    let Value::Object(envs) = serde_json::from_str(&text).map_err(|e| invalid(e.to_string()))?
    else {
        return Err(invalid("the top level must be an object".to_owned()));
    };
    if let Some((name, _)) = envs.iter().find(|(_, v)| !v.is_object()) {
        return Err(invalid(format!("environment `{name}` must be an object")));
    }
    Ok(envs)
}

fn fill(set: &mut EnvSet, path: &Path, envs: &Environments, name: &str, visibility: Visibility) {
    let Some(Value::Object(values)) = envs.get(name) else {
        return;
    };
    let source = ValueSource {
        file: path.to_path_buf(),
        environment: name.to_owned(),
        visibility,
    };
    set.auth.extend(auth_configs(values, &source));
    let target: &mut BTreeMap<String, EnvVariable> = match visibility {
        Visibility::Public => &mut set.public,
        Visibility::Private => &mut set.private,
    };
    target.extend(values.iter().map(|(key, value)| {
        let variable = EnvVariable {
            value: value.clone(),
            source: source.clone(),
        };
        (key.clone(), variable)
    }));
}

fn auth_configs(values: &Map<String, Value>, source: &ValueSource) -> Vec<AuthConfig> {
    let Some(Value::Object(auth)) = values.get("Security").and_then(|s| s.get("Auth")) else {
        return Vec::new();
    };
    auth.iter()
        .map(|(id, raw)| AuthConfig {
            id: id.clone(),
            auth_type: raw.get("Type").and_then(Value::as_str).map(str::to_owned),
            raw: raw.clone(),
            source: source.clone(),
        })
        .collect()
}
