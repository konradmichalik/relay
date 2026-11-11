//! Response bodies of this window's runs, kept in memory for `relay-body://run/...` URLs. Bodies
//! are masked like the run events. The store is bounded: the oldest bodies go first once either
//! limit is exceeded, so a long session cannot grow without end; history keeps older ones.

use std::collections::VecDeque;

/// Bodies kept at most.
pub const MAX_BODIES: usize = 200;
/// Bytes kept at most over all bodies.
pub const MAX_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

pub struct BodyStore {
    max_bodies: usize,
    max_bytes: usize,
    bytes: usize,
    /// Oldest first; keyed by run id and request id.
    entries: VecDeque<((String, String), Body)>,
}

impl Default for BodyStore {
    fn default() -> Self {
        Self::with_limits(MAX_BODIES, MAX_BYTES)
    }
}

impl BodyStore {
    pub fn with_limits(max_bodies: usize, max_bytes: usize) -> Self {
        Self {
            max_bodies,
            max_bytes,
            bytes: 0,
            entries: VecDeque::new(),
        }
    }

    /// Stores `body`, replacing an earlier body of the same request in the same run.
    pub fn insert(&mut self, run_id: &str, request_id: &str, body: Body) {
        let key = (run_id.to_owned(), request_id.to_owned());
        if let Some(index) = self.entries.iter().position(|(k, _)| *k == key)
            && let Some((_, old)) = self.entries.remove(index)
        {
            self.bytes -= old.bytes.len();
        }
        self.bytes += body.bytes.len();
        self.entries.push_back((key, body));
        while self.entries.len() > self.max_bodies || self.bytes > self.max_bytes {
            let Some((_, dropped)) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= dropped.bytes.len();
        }
    }

    pub fn get(&self, run_id: &str, request_id: &str) -> Option<&Body> {
        self.entries
            .iter()
            .find(|((run, request), _)| run == run_id && request == request_id)
            .map(|(_, body)| body)
    }

    /// Bodies of a closed workspace are of no use to the next one.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(len: usize) -> Body {
        Body {
            content_type: None,
            bytes: vec![b'x'; len],
        }
    }

    #[test]
    fn the_oldest_bodies_go_first_when_the_count_is_exceeded() {
        let mut store = BodyStore::with_limits(2, 1000);
        store.insert("r1", "a", body(1));
        store.insert("r1", "b", body(1));
        store.insert("r2", "a", body(1));
        assert!(store.get("r1", "a").is_none());
        assert!(store.get("r1", "b").is_some());
        assert!(store.get("r2", "a").is_some());
    }

    #[test]
    fn the_oldest_bodies_go_first_when_the_bytes_are_exceeded() {
        let mut store = BodyStore::with_limits(10, 10);
        store.insert("r1", "a", body(6));
        store.insert("r1", "b", body(6));
        assert!(store.get("r1", "a").is_none());
        assert_eq!(store.get("r1", "b").map(|b| b.bytes.len()), Some(6));
    }

    #[test]
    fn a_body_larger_than_the_limit_is_not_kept() {
        let mut store = BodyStore::with_limits(10, 10);
        store.insert("r1", "a", body(11));
        assert!(store.get("r1", "a").is_none());
    }

    #[test]
    fn the_same_request_in_the_same_run_replaces_its_body() {
        let mut store = BodyStore::with_limits(10, 10);
        store.insert("r1", "a", body(6));
        store.insert("r1", "a", body(4));
        store.insert("r1", "b", body(6));
        assert_eq!(store.get("r1", "a").map(|b| b.bytes.len()), Some(4));
        assert!(store.get("r1", "b").is_some());
    }
}
