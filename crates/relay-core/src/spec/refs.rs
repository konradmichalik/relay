//! `$ref` lookup across the loaded documents, without any I/O: the loader
//! reads every referenced file up front and records where each file
//! reference leads.

use std::collections::HashMap;
use std::path::PathBuf;

use percent_encoding::percent_decode_str;
use serde_json::{Map, Value};

use super::diagnostic::SourceLocation;
use super::model::DocumentId;
use super::source::KeyLines;

/// Hops a chain of `$ref`s may take before it counts as a cycle.
const MAX_HOPS: usize = 32;

pub(crate) struct Document {
    pub label: String,
    pub path: Option<PathBuf>,
    pub value: Value,
    pub lines: KeyLines,
}

/// What a `$ref` string names.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RefTarget<'a> {
    /// `#/components/schemas/Book`; the pointer is percent-decoded.
    Local(String),
    /// `schemas/book.yaml#/Book` or `schemas/book.yaml`; `file` is still encoded.
    File { file: &'a str, pointer: String },
    /// `https://…`, `//host/…`, `urn:…`: never fetched while loading.
    Remote,
}

pub(crate) fn parse_ref(reference: &str) -> RefTarget<'_> {
    let (file, fragment) = reference.split_once('#').unwrap_or((reference, ""));
    let pointer = percent_decode_str(fragment)
        .decode_utf8_lossy()
        .into_owned();
    if file.is_empty() {
        return RefTarget::Local(pointer);
    }
    if file.starts_with("//") || has_scheme(file) {
        return RefTarget::Remote;
    }
    RefTarget::File { file, pointer }
}

/// `scheme:` per RFC 3986, but not a Windows drive letter (`C:`).
fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// A `$ref` followed to its target.
#[derive(Debug, Clone)]
pub struct Resolved<'a> {
    pub document: DocumentId,
    /// JSON pointer of the target inside `document`.
    pub pointer: String,
    pub value: &'a Value,
}

pub(crate) struct Documents {
    pub docs: Vec<Document>,
    /// `(referring document, file part of the $ref)` to the loaded document.
    pub file_refs: HashMap<(DocumentId, String), DocumentId>,
}

impl Documents {
    pub fn new(root: Document) -> Self {
        Self {
            docs: vec![root],
            file_refs: HashMap::new(),
        }
    }

    pub fn get(&self, id: DocumentId) -> &Document {
        &self.docs[id.0]
    }

    pub fn label(&self, id: DocumentId) -> &str {
        &self.get(id).label
    }

    /// The target of `reference` written in document `from`.
    pub fn target(&self, from: DocumentId, reference: &str) -> Option<(DocumentId, String)> {
        match parse_ref(reference) {
            RefTarget::Local(pointer) => Some((from, pointer)),
            RefTarget::File { file, pointer } => self
                .file_refs
                .get(&(from, file.to_owned()))
                .map(|&doc| (doc, pointer)),
            RefTarget::Remote => None,
        }
    }

    pub fn lookup(&self, doc: DocumentId, pointer: &str) -> Option<&Value> {
        self.docs.get(doc.0)?.value.pointer(pointer)
    }

    /// Follows `$ref` while `value` is a reference object; stops at a cycle,
    /// an unresolved reference or after [`MAX_HOPS`].
    pub fn follow<'a>(
        &'a self,
        mut doc: DocumentId,
        mut pointer: String,
        mut value: &'a Value,
    ) -> (DocumentId, String, &'a Value) {
        for _ in 0..MAX_HOPS {
            let Some(reference) = value.get("$ref").and_then(Value::as_str) else {
                break;
            };
            let Some((next_doc, next_pointer)) = self.target(doc, reference) else {
                break;
            };
            let Some(next) = self.lookup(next_doc, &next_pointer) else {
                break;
            };
            doc = next_doc;
            pointer = next_pointer;
            value = next;
        }
        (doc, pointer, value)
    }

    pub fn resolve<'a>(&'a self, from: DocumentId, reference: &str) -> Option<Resolved<'a>> {
        let (document, pointer) = self.target(from, reference)?;
        let value = self.lookup(document, &pointer)?;
        Some(Resolved {
            document,
            pointer,
            value,
        })
    }

    /// The line of `pointer`, or of its nearest ancestor that has one.
    pub fn location(&self, doc: DocumentId, pointer: &str) -> Option<SourceLocation> {
        let document = self.docs.get(doc.0)?;
        let mut current = pointer;
        loop {
            if let Some(&(line, column)) = document.lines.get(current) {
                return Some(SourceLocation {
                    source: document.label.clone(),
                    line,
                    column,
                });
            }
            let idx = current.rfind('/')?;
            current = &current[..idx];
        }
    }

    /// A copy of `value` (from `doc`) with every reachable `$ref` rewritten to
    /// `#/$defs/<name>` and the targets collected under `$defs`.
    pub fn bundle(&self, doc: DocumentId, value: &Value) -> Value {
        let mut bundler = Bundler {
            docs: self,
            names: HashMap::new(),
            queue: Vec::new(),
            used: HashMap::new(),
        };
        let mut root = bundler.rewrite(doc, value);
        let mut defs = Map::new();
        let mut next = 0;
        while next < bundler.queue.len() {
            let (target_doc, pointer, name) = bundler.queue[next].clone();
            next += 1;
            let rewritten = match self.lookup(target_doc, &pointer) {
                Some(target) => bundler.rewrite(target_doc, target),
                None => Value::Bool(true),
            };
            defs.insert(name, rewritten);
        }
        if defs.is_empty() {
            return root;
        }
        match &mut root {
            // Draft 4 ignores siblings of `$ref`, so a reference at the root gets wrapped.
            Value::Object(map) if !map.contains_key("$ref") => {
                let existing = map
                    .entry("$defs")
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(existing) = existing {
                    existing.extend(defs);
                }
                root
            }
            _ => {
                let mut map = Map::new();
                map.insert("allOf".into(), Value::Array(vec![root]));
                map.insert("$defs".into(), Value::Object(defs));
                Value::Object(map)
            }
        }
    }
}

struct Bundler<'d> {
    docs: &'d Documents,
    names: HashMap<(DocumentId, String), String>,
    queue: Vec<(DocumentId, String, String)>,
    used: HashMap<String, usize>,
}

impl Bundler<'_> {
    fn rewrite(&mut self, doc: DocumentId, value: &Value) -> Value {
        match value {
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| {
                        let item = match (key.as_str(), item) {
                            ("$ref", Value::String(reference)) => self.reference(doc, reference),
                            _ => self.rewrite(doc, item),
                        };
                        (key.clone(), item)
                    })
                    .collect(),
            ),
            Value::Array(items) => {
                Value::Array(items.iter().map(|item| self.rewrite(doc, item)).collect())
            }
            other => other.clone(),
        }
    }

    /// Unresolvable references stay as written, so a validator reports them.
    fn reference(&mut self, doc: DocumentId, reference: &str) -> Value {
        let Some(target) = self.docs.target(doc, reference) else {
            return Value::String(reference.to_owned());
        };
        if self.docs.lookup(target.0, &target.1).is_none() {
            return Value::String(reference.to_owned());
        }
        if let Some(name) = self.names.get(&target) {
            return Value::String(format!("#/$defs/{name}"));
        }
        let name = self.unique_name(&target.1);
        self.names.insert(target.clone(), name.clone());
        self.queue.push((target.0, target.1, name.clone()));
        Value::String(format!("#/$defs/{name}"))
    }

    fn unique_name(&mut self, pointer: &str) -> String {
        let base = pointer
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("root")
            .replace("~1", "_")
            .replace("~0", "_");
        let count = self.used.entry(base.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            base
        } else {
            format!("{base}_{count}")
        }
    }
}
