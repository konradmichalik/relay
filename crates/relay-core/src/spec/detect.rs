//! Finding spec files in a workspace (concept §7.2) without parsing them.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::source::SpecFormat;
use crate::paths::{PathError, canonical_or_same, trusted_path};
use crate::workspace::spec_walker;

/// Bytes read to find the root key. Root keys sit at column 0 and
/// `openapi`/`swagger` comes first in practice, so a long `info` block is the
/// only thing that can push it further.
const SNIFF_BYTES: u64 = 64 * 1024;

/// Folders whose YAML and JSON files are checked for a spec root key.
const SPEC_DIRS: [&str; 3] = ["docs", "api", "spec"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecKind {
    OpenApi,
    Swagger,
}

/// The root key found by [`sniff`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecRoot {
    pub kind: SpecKind,
    /// The value as written (`3.1.0`, `2.0`), quotes removed.
    pub version: String,
}

/// A spec file found by [`detect`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecFile {
    pub path: PathBuf,
    /// `path` relative to the root, for display.
    pub relative: PathBuf,
    pub format: SpecFormat,
    pub root: SpecRoot,
    /// A symlink that resolves outside the root (concept §12.1).
    pub outside_root: bool,
}

/// Spec files below `root`, sorted by path. Candidates are
/// `openapi.{yaml,yml,json}`, `swagger.{yaml,yml,json}`, `*.openapi.{yaml,yml,json}`
/// anywhere, and every `.yaml`, `.yml` or `.json` file below a `docs`, `api`
/// or `spec` folder. A candidate counts only when [`sniff`] finds an
/// `openapi` or `swagger` root key in its first 64 KiB. The walk skips what
/// the workspace scan skips (hidden folders, `node_modules`, `vendor`,
/// `target`, `var`, `.gitignore`d entries).
#[must_use]
pub fn detect(root: &Path) -> Vec<SpecFile> {
    let root = canonical_or_same(root);
    let mut found: Vec<SpecFile> = spec_walker(&root)
        .flatten()
        .filter(|entry| {
            entry
                .file_type()
                .is_some_and(|t| t.is_file() || t.is_symlink())
        })
        .filter_map(|entry| {
            let path = entry.into_path();
            let relative = path.strip_prefix(&root).unwrap_or(&path).to_path_buf();
            let format = SpecFormat::from_path(&path)?;
            if !is_candidate(&relative) || !path.is_file() {
                return None;
            }
            let spec_root = sniff(&read_head(&path)?)?;
            Some(SpecFile {
                outside_root: matches!(
                    trusted_path(&path, &root, false),
                    Err(PathError::OutsideWorkspace)
                ),
                path,
                relative,
                format,
                root: spec_root,
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn read_head(path: &Path) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(SNIFF_BYTES)
        .read_to_end(&mut head)
        .ok()?;
    Some(head)
}

fn is_candidate(relative: &Path) -> bool {
    let Some(name) = relative.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if SpecFormat::from_path(relative).is_none() {
        return false;
    }
    let name = name.to_ascii_lowercase();
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(stem, _)| stem);
    if stem == "openapi" || stem == "swagger" || stem.ends_with(".openapi") {
        return true;
    }
    relative.parent().is_some_and(|dir| {
        dir.components().any(|c| {
            let name = c.as_os_str().to_string_lossy().to_ascii_lowercase();
            SPEC_DIRS.contains(&name.as_str())
        })
    })
}

/// The `openapi` or `swagger` root key of a JSON or YAML text, found without
/// parsing it. Truncated input is fine; the first match wins.
#[must_use]
pub fn sniff(head: &[u8]) -> Option<SpecRoot> {
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}');
    match SpecFormat::sniff(text) {
        SpecFormat::Json => sniff_json(text),
        SpecFormat::Yaml => sniff_yaml(text),
    }
}

fn kind_of(key: &str) -> Option<SpecKind> {
    match key {
        "openapi" => Some(SpecKind::OpenApi),
        "swagger" => Some(SpecKind::Swagger),
        _ => None,
    }
}

/// Root keys of a block mapping start at column 0.
fn sniff_yaml(text: &str) -> Option<SpecRoot> {
    for line in text.lines() {
        if line.starts_with([' ', '\t', '#', '-', '%']) || line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().trim_matches(['"', '\'']);
        if let Some(kind) = kind_of(key) {
            let value = value.split(" #").next().unwrap_or_default().trim();
            let version = value.trim_matches(['"', '\'']).to_owned();
            return (!version.is_empty()).then_some(SpecRoot { kind, version });
        }
    }
    None
}

/// Tracks nesting and strings so only keys of the root object count.
fn sniff_json(text: &str) -> Option<SpecRoot> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b'"' => {
                let end = string_end(bytes, i)?;
                if depth == 1
                    && let Some(kind) = kind_of(&text[i + 1..end])
                    && let Some(version) = json_value_after(&text[end + 1..])
                {
                    return Some(SpecRoot { kind, version });
                }
                i = end;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn string_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// The string or number after `:` when the key really is a key.
fn json_value_after(rest: &str) -> Option<String> {
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        return quoted.split_once('"').map(|(v, _)| v.to_owned());
    }
    let end = rest
        .find([',', '}', ' ', '\n', '\r', '\t'])
        .unwrap_or(rest.len());
    (end > 0).then(|| rest[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Option<(SpecKind, String)> {
        sniff(text.as_bytes()).map(|r| (r.kind, r.version))
    }

    #[test]
    fn yaml_root_keys() {
        assert_eq!(
            version("# comment\n---\nopenapi: \"3.1.0\" # x\ninfo: {}\n"),
            Some((SpecKind::OpenApi, "3.1.0".into()))
        );
        assert_eq!(
            version("swagger: '2.0'\n"),
            Some((SpecKind::Swagger, "2.0".into()))
        );
        assert_eq!(
            version("info:\n  openapi: 3.0.0\n"),
            None,
            "nested keys do not count"
        );
        assert_eq!(version("name: openapi\n"), None);
    }

    #[test]
    fn json_root_keys() {
        assert_eq!(
            version("{\"info\": {\"openapi\": \"x\"}, \"openapi\" : \"3.0.3\"}"),
            Some((SpecKind::OpenApi, "3.0.3".into()))
        );
        assert_eq!(
            version("{\"swagger\":2.0}"),
            Some((SpecKind::Swagger, "2.0".into()))
        );
        assert_eq!(
            version("{\"a\": \"openapi\", \"b\": 1}"),
            None,
            "values are not keys"
        );
        assert_eq!(version("[{\"openapi\": \"3.1.0\"}]"), None);
    }

    #[test]
    fn candidates_by_name_and_folder() {
        for yes in [
            "openapi.yaml",
            "a/Swagger.JSON",
            "x/petstore.openapi.yml",
            "docs/v1/api.yaml",
            "api/x.json",
        ] {
            assert!(is_candidate(Path::new(yes)), "{yes}");
        }
        for no in ["package.json", "config/app.yaml", "openapi.txt", "docs"] {
            assert!(!is_candidate(Path::new(no)), "{no}");
        }
    }
}
