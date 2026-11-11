use std::fmt::Write as _;

use serde::{Serialize, Serializer};
use sha2::{Digest as _, Sha256};

/// SHA-256 of a file's bytes, kept instead of the bytes the editor loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// Lowercase hex, as the app passes the hash to its view and back.
    #[must_use]
    pub fn to_hex(&self) -> String {
        self.0.iter().fold(String::with_capacity(64), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
    }
}

/// Lowercase hex, so the value is readable in the IPC payload.
impl Serialize for ContentHash {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

/// What an external change on disk means for an open buffer (concept §6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExternalChange {
    /// The disk still holds what the editor loaded, e.g. after its own save.
    Unchanged,
    /// No unsaved edits: replace the buffer without asking.
    ReloadSilently,
    /// Unsaved edits and a different disk version: show the conflict toast.
    Conflict,
}

/// Decides from the hash of the content the editor last loaded or saved,
/// whether the buffer has unsaved edits, and the bytes now on disk.
#[must_use]
pub fn external_change(loaded: &ContentHash, dirty: bool, on_disk: &[u8]) -> ExternalChange {
    if ContentHash::of(on_disk) == *loaded {
        ExternalChange::Unchanged
    } else if dirty {
        ExternalChange::Conflict
    } else {
        ExternalChange::ReloadSilently
    }
}
