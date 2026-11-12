//! Environment files of VS Code REST Client and httpYac, which relay, like `ijhttp`, does not
//! read. They often hold secrets, so detection looks at names and, for `settings.json`, at the
//! presence of one key; no value is ever returned.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const SETTINGS: &str = ".vscode/settings.json";
const SETTINGS_KEY: &str = "\"rest-client.environmentVariables\"";
const HTTPYAC_CONFIGS: &[&str] = &["httpyac.config.js", ".httpyac.json", ".httpyac.js"];
const MOVE_VALUES: &str = "Move shared values into `http-client.env.json` and secrets into \
`http-client.private.env.json`";

/// An environment file of another tool, with what to do instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignEnvFile {
    pub path: PathBuf,
    /// `dialect.rest_client.env_file`, `dialect.rest_client.dotenv_file` or `dialect.httpyac.env_file`.
    pub code: &'static str,
    pub message: String,
}

/// REST Client settings and httpYac configs in each workspace root, plus a `.env` in each of
/// `dotenv_dirs`, the folders of files that use `{{$dotenv}}`. Sorted by path, each once.
#[must_use]
pub fn foreign_env_files(
    roots: &BTreeSet<PathBuf>,
    dotenv_dirs: &BTreeSet<PathBuf>,
) -> Vec<ForeignEnvFile> {
    let mut found: Vec<_> = roots.iter().flat_map(|root| in_root(root)).collect();
    for dir in dotenv_dirs {
        let path = dir.join(".env");
        if path.is_file() {
            found.push(ForeignEnvFile {
                path,
                code: "dialect.rest_client.dotenv_file",
                message: "`{{$dotenv NAME}}` reads this file in VS Code REST Client and httpYac; IntelliJ, \
ijhttp and relay do not read `.env` files. Move the values the requests use into \
`http-client.private.env.json`"
                    .to_owned(),
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.dedup_by(|a, b| a.path == b.path);
    found
}

fn in_root(root: &Path) -> Vec<ForeignEnvFile> {
    let mut found = Vec::new();
    let settings = root.join(SETTINGS);
    if has_rest_client_environments(&settings) {
        found.push(ForeignEnvFile {
            path: settings,
            code: "dialect.rest_client.env_file",
            message: format!(
                "VS Code REST Client reads environments from `rest-client.environmentVariables` here; \
IntelliJ, ijhttp and relay do not. {MOVE_VALUES}"
            ),
        });
    }
    for name in HTTPYAC_CONFIGS {
        let path = root.join(name);
        if path.is_file() {
            found.push(ForeignEnvFile {
                path,
                code: "dialect.httpyac.env_file",
                message: format!(
                    "httpYac reads environments and settings from this file; IntelliJ, ijhttp and relay \
do not. {MOVE_VALUES}"
                ),
            });
        }
    }
    found
}

/// Textual, because `settings.json` allows comments and trailing commas.
fn has_rest_client_environments(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.contains(SETTINGS_KEY))
}
