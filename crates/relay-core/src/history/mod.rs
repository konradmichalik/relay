//! Response history per request (concept §6.3, M2-08): newest first, capped, bodies cut above a
//! limit. The caller passes the folder (the app's data folder); the core never picks a location.
//!
//! Layout: one folder per request key, named by a hash of the key, holding `index.json` (the
//! entries, newest first, without bodies) and one `<entry id>.body` file per entry. Bodies stay
//! out of the index so an append rewrites a few kilobytes, not up to 50 bodies. Every file is
//! written through a temporary file and a rename; the body goes first, so a crash leaves at
//! most an unreferenced body, never an entry without one.
//!
//! What is stored is what the run's events carry, so private values are masked as in the JSON
//! report unless the run shows secrets.

mod record;

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::paths::replace_private_file;

pub use record::{Entry, Listed, Record, Recorder, StoredError, StoredResponse};

/// Entries kept per request.
pub const DEFAULT_ENTRIES: usize = 50;
/// Bodies above this many bytes are stored cut to it.
pub const DEFAULT_BODY_LIMIT: usize = 1024 * 1024;

const INDEX: &str = "index.json";
const SCHEMA_VERSION: u32 = 1;

/// History of every request of one workspace, under one folder.
pub struct HistoryStore {
    dir: PathBuf,
    entries: usize,
    body_limit: usize,
    /// Appends read, change and rewrite an index; one at a time per store.
    lock: Mutex<()>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    schema_version: u32,
    /// Kept to tell a hash collision from the right key.
    key: String,
    entries: Vec<Entry>,
}

impl HistoryStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            entries: DEFAULT_ENTRIES,
            body_limit: DEFAULT_BODY_LIMIT,
            lock: Mutex::new(()),
        }
    }

    /// Keep at most `entries` per request (at least one) and `body_limit` bytes per body.
    #[must_use]
    pub fn with_limits(self, entries: usize, body_limit: usize) -> Self {
        Self {
            entries: entries.max(1),
            body_limit,
            ..self
        }
    }

    /// Adds `record` as the newest entry of `key` and drops entries beyond the cap.
    pub fn append(&self, key: &str, record: &Record) -> io::Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = self.key_dir(key);
        std::fs::create_dir_all(&dir)?;
        let (body, truncated) = cut(&record.body, self.body_limit);
        let entry = Entry::new(uuid::Uuid::new_v4().to_string(), record, truncated);
        replace_private_file(&dir, &body_name(&entry.id), body)?;
        // An unreadable index is replaced: history is a convenience, not a record to repair.
        let mut entries = read_index(&dir, key).unwrap_or_default();
        entries.insert(0, entry);
        let dropped = entries.split_off(self.entries.min(entries.len()));
        write_index(&dir, key, entries)?;
        for entry in dropped {
            let _ = std::fs::remove_file(dir.join(body_name(&entry.id)));
        }
        Ok(())
    }

    /// Entries of `key`, newest first; empty when there are none.
    pub fn list(&self, key: &str) -> io::Result<Vec<Listed>> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let entries = read_index(&self.key_dir(key), key)?;
        let total = entries.len();
        Ok(entries
            .into_iter()
            .enumerate()
            .map(|(index, entry)| Listed {
                position: index + 1,
                total,
                entry,
            })
            .collect())
    }

    /// The entry at `position` (1 is the newest) with its body.
    pub fn get(&self, key: &str, position: usize) -> io::Result<Option<StoredResponse>> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = self.key_dir(key);
        let Some(index) = position.checked_sub(1) else {
            return Ok(None);
        };
        let Some(entry) = read_index(&dir, key)?.into_iter().nth(index) else {
            return Ok(None);
        };
        let body = std::fs::read(dir.join(body_name(&entry.id)))?;
        Ok(Some(StoredResponse { entry, body }))
    }

    /// The stored body of the entry `id` of `key`; `None` when `key` has no such entry.
    pub fn body(&self, key: &str, id: &str) -> io::Result<Option<Vec<u8>>> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = self.key_dir(key);
        // Only ids from the index name a file, so a crafted id cannot leave the folder.
        if !read_index(&dir, key)?.iter().any(|entry| entry.id == id) {
            return Ok(None);
        }
        std::fs::read(dir.join(body_name(id))).map(Some)
    }

    /// Removes every entry of `key`.
    pub fn clear(&self, key: &str) -> io::Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_dir_all(self.key_dir(key)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Removes the history of every request in this store's folder (Settings › Privacy).
    pub fn clear_all(&self) -> io::Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_dir_all(&self.dir) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Keys are paths and names from the repository; hashing keeps them out of file names.
    fn key_dir(&self, key: &str) -> PathBuf {
        let digest = Sha256::digest(key.as_bytes());
        let name = digest[..16].iter().fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        });
        self.dir.join(name)
    }
}

fn body_name(id: &str) -> String {
    format!("{id}.body")
}

/// Entries of `key` in `dir`; none when the folder is new or belongs to another key.
fn read_index(dir: &Path, key: &str) -> io::Result<Vec<Entry>> {
    let bytes = match std::fs::read(dir.join(INDEX)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let index: Index = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    Ok(if index.key == key {
        index.entries
    } else {
        Vec::new()
    })
}

fn write_index(dir: &Path, key: &str, entries: Vec<Entry>) -> io::Result<()> {
    let index = Index {
        schema_version: SCHEMA_VERSION,
        key: key.to_owned(),
        entries,
    };
    let json = serde_json::to_vec(&index).map_err(io::Error::other)?;
    replace_private_file(dir, INDEX, &json).map(|_| ())
}

/// At most `limit` bytes; a UTF-8 body is cut before a split character so it stays text.
fn cut(body: &[u8], limit: usize) -> (&[u8], bool) {
    if body.len() <= limit {
        return (body, false);
    }
    let head = &body[..limit];
    let end = match std::str::from_utf8(head) {
        Err(error) if error.error_len().is_none() && std::str::from_utf8(body).is_ok() => {
            error.valid_up_to()
        }
        _ => limit,
    };
    (&body[..end], true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_bodies_are_cut_at_the_limit() {
        assert_eq!(
            cut(&[0xff, 0xfe, 0xc3, 0xa9], 3),
            (&[0xff, 0xfe, 0xc3][..], true)
        );
        assert_eq!(cut("aé".as_bytes(), 2), (&b"a"[..], true));
        assert_eq!(cut(b"ab", 2), (&b"ab"[..], false));
    }
}
