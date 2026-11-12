//! Compiled JSON Schema validators, kept with the [`super::Spec`] they come from.
//!
//! Bundling, translating and compiling a schema costs far more than validating a body against
//! it, and a run sends the same operation many times. The cache lives as long as the spec: a CLI
//! run loads the spec once, the app keeps it in its state, so the second response of an
//! operation reuses the validator of the first.
//!
//! Entries are keyed by where the schema sits in the spec and the direction, and compared by
//! value on a hit: Swagger 2.0 form bodies are synthesised from several parameters and carry
//! the pointer of the first one, which several operations can share.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use jsonschema::Validator;
use serde_json::Value;

use super::model::{DocumentId, Schema};
use super::translate::Direction;

/// A schema ready for validation, or why it cannot be used.
pub(crate) struct Compiled {
    pub validator: Validator,
    /// The translated schema, to describe what a failing keyword expected.
    pub schema: Value,
    /// References that resolve nowhere, as written.
    pub unresolved: Vec<String>,
}

pub(crate) type Entry = Arc<Result<Compiled, String>>;

type Key = (DocumentId, String, Direction);

#[derive(Default)]
pub(crate) struct Validators {
    entries: Mutex<HashMap<Key, Vec<(Value, Entry)>>>,
    #[cfg(test)]
    pub compiled: std::sync::atomic::AtomicUsize,
}

impl Validators {
    /// The cached entry for `schema`, compiled with `compile` on the first request. The lock is
    /// not held while compiling; two threads may compile the same schema once each.
    pub(crate) fn get_or_compile(
        &self,
        schema: &Schema,
        direction: Direction,
        compile: impl FnOnce() -> Result<Compiled, String>,
    ) -> Entry {
        let key = (schema.document, schema.pointer.clone(), direction);
        if let Some(entry) = self.find(&key, &schema.value) {
            return entry;
        }
        #[cfg(test)]
        self.compiled
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let entry = Arc::new(compile());
        self.lock()
            .entry(key)
            .or_default()
            .push((schema.value.clone(), Arc::clone(&entry)));
        entry
    }

    fn find(&self, key: &Key, value: &Value) -> Option<Entry> {
        self.lock()
            .get(key)?
            .iter()
            .find(|(source, _)| source == value)
            .map(|(_, entry)| Arc::clone(entry))
    }

    /// A panic while the lock was held leaves complete entries behind, so the map stays usable.
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Vec<(Value, Entry)>>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
