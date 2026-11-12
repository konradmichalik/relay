//! Line numbers of env file keys. `serde_json` keeps no positions, so the variables screen and
//! the hover find a key's line with a small scan of the JSON text; values are never kept.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use super::ValueSource;

/// The 1-based line of every top-level key of `environment` in the text of an env file; the
/// first occurrence wins. Empty when the text is not an object of objects or lacks it.
#[must_use]
pub fn key_lines(text: &str, environment: &str) -> BTreeMap<String, usize> {
    let bytes = text.as_bytes();
    let mut lines = BTreeMap::new();
    let mut line = 1;
    let mut depth = 0usize;
    let mut current: Option<String> = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => line += 1,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth < 2 {
                    current = None;
                }
            }
            b'"' => {
                let start = i;
                i = string_end(bytes, i);
                let is_key = next_significant(bytes, i + 1) == Some(b':');
                if is_key && let Ok(key) = serde_json::from_str::<String>(&text[start..=i]) {
                    match depth {
                        1 => current = Some(key),
                        2 if current.as_deref() == Some(environment) => {
                            lines.entry(key).or_insert(line);
                        }
                        _ => {}
                    }
                }
                // Strings in JSON cannot span lines, so `line` stays right.
            }
            _ => {}
        }
        i += 1;
    }
    lines
}

/// Index of the closing quote of the string starting at `start`, or the last index.
fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i,
            _ => i += 1,
        }
    }
    bytes.len().saturating_sub(1)
}

fn next_significant(bytes: &[u8], from: usize) -> Option<u8> {
    bytes
        .get(from..)?
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace())
}

/// [`key_lines`] per env file and environment, each file read at most once.
#[derive(Debug, Default)]
pub struct EnvLines {
    read: HashMap<(PathBuf, String), BTreeMap<String, usize>>,
}

impl EnvLines {
    /// The line of `name` in the file and environment of `source`; `None` when the file cannot
    /// be read or the key is not found.
    pub fn line(&mut self, source: &ValueSource, name: &str) -> Option<usize> {
        let key = (source.file.clone(), source.environment.clone());
        self.read
            .entry(key)
            .or_insert_with(|| read_lines(&source.file, &source.environment))
            .get(name)
            .copied()
    }
}

fn read_lines(path: &Path, environment: &str) -> BTreeMap<String, usize> {
    fs::read_to_string(path)
        .map(|text| key_lines(&text, environment))
        .unwrap_or_default()
}
