//! Reading a spec and every local file its `$ref`s name.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use serde_json::Value;

use super::Spec;
use super::diagnostic::{SpecDiagnostic, SpecDiagnosticKind};
use super::index;
use super::model::DocumentId;
use super::refs::{Document, Documents, RefTarget, parse_ref};
use super::source::{SpecFormat, parse};
use crate::paths::{PathError, canonical_or_same, trusted_path};

/// Trust for file references (concept §12.1, decision D12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOptions {
    /// Files a `$ref` names must resolve inside this folder, symlinks resolved.
    pub root: PathBuf,
    /// Lifts the check, like `--allow-outside-workspace` or a trusted workspace.
    pub allow_outside_workspace: bool,
}

impl LoadOptions {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            allow_outside_workspace: false,
        }
    }
}

/// Loads the spec at `path`. The file itself is read wherever it is, since the
/// caller chose it; only the files its `$ref`s name are checked against
/// `options`. The error is the reason the spec cannot be used (unreadable,
/// invalid syntax, not a spec, unsupported version), with file and line where
/// known; problems that leave the rest usable are in [`Spec::diagnostics`].
pub fn load_file(path: &Path, options: &LoadOptions) -> Result<Spec, SpecDiagnostic> {
    let label = path.display().to_string();
    let bytes = std::fs::read(path).map_err(|err| {
        SpecDiagnostic::error(
            SpecDiagnosticKind::Unreadable,
            &label,
            None,
            format!("cannot read {label}: {err}"),
        )
    })?;
    // Canonical, so a `$ref` back into the spec file finds the loaded document.
    let document = read_document(&bytes, Some(&canonical_or_same(path)), &label)?;
    Loader::new(document, Some(options)).finish()
}

/// Loads a spec from memory, such as a cached copy of a remote spec. `label`
/// names the source in diagnostics. References to other files are not
/// followed, because there is no folder to resolve them against; each is
/// reported as [`SpecDiagnosticKind::UnresolvedRef`].
pub fn load_bytes(bytes: &[u8], label: &str) -> Result<Spec, SpecDiagnostic> {
    let document = read_document(bytes, None, label)?;
    Loader::new(document, None).finish()
}

fn read_document(
    bytes: &[u8],
    path: Option<&Path>,
    label: &str,
) -> Result<Document, SpecDiagnostic> {
    let text = std::str::from_utf8(bytes).map_err(|err| {
        SpecDiagnostic::error(
            SpecDiagnosticKind::InvalidSyntax,
            label,
            None,
            format!("not UTF-8 text: {err}"),
        )
    })?;
    let format = path
        .and_then(SpecFormat::from_path)
        .unwrap_or_else(|| SpecFormat::sniff(text));
    let parsed = parse(text, format, label)?;
    Ok(Document {
        label: label.to_owned(),
        path: path.map(Path::to_path_buf),
        value: parsed.value,
        lines: parsed.lines,
    })
}

struct Loader<'o> {
    docs: Documents,
    options: Option<&'o LoadOptions>,
    diagnostics: Vec<SpecDiagnostic>,
    /// `(document, $ref)` pairs already reported, so a broken reference used
    /// a hundred times yields one warning.
    reported: HashSet<(DocumentId, String)>,
    /// Files that failed to load, by canonical path.
    failed: HashSet<PathBuf>,
}

enum Segment<'a> {
    Key(&'a str),
    Index(usize),
}

impl<'o> Loader<'o> {
    fn new(root: Document, options: Option<&'o LoadOptions>) -> Self {
        Self {
            docs: Documents::new(root),
            options,
            diagnostics: Vec::new(),
            reported: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    fn finish(mut self) -> Result<Spec, SpecDiagnostic> {
        let mut next = 0;
        while next < self.docs.docs.len() {
            let doc = DocumentId(next);
            let refs = collect_refs(&self.docs.get(doc).value);
            for (pointer, reference) in refs {
                self.check_ref(doc, &pointer, &reference);
            }
            next += 1;
        }
        index::build(self.docs, self.diagnostics)
    }

    fn check_ref(&mut self, doc: DocumentId, at: &str, reference: &str) {
        if self.reported.contains(&(doc, reference.to_owned())) {
            return;
        }
        let problem = match parse_ref(reference) {
            RefTarget::Remote => Some((
                SpecDiagnosticKind::RemoteRef,
                format!("`{reference}` points to a URL; relay does not fetch it"),
            )),
            RefTarget::Local(pointer) => self
                .docs
                .lookup(doc, &pointer)
                .is_none()
                .then(|| unresolved(reference)),
            RefTarget::File { file, pointer } => {
                self.load_file_ref(doc, file).map_or_else(Some, |target| {
                    self.docs
                        .lookup(target, &pointer)
                        .is_none()
                        .then(|| unresolved(reference))
                })
            }
        };
        if let Some((kind, message)) = problem {
            self.reported.insert((doc, reference.to_owned()));
            let label = self.docs.label(doc).to_owned();
            let location = self.docs.location(doc, at);
            self.diagnostics
                .push(SpecDiagnostic::warning(kind, &label, location, message));
        }
    }

    /// The document `file` (as written in a `$ref` of `from`) refers to,
    /// loading it on first use.
    fn load_file_ref(
        &mut self,
        from: DocumentId,
        file: &str,
    ) -> Result<DocumentId, (SpecDiagnosticKind, String)> {
        if let Some(&id) = self.docs.file_refs.get(&(from, file.to_owned())) {
            return Ok(id);
        }
        let (Some(options), Some(base)) = (
            self.options,
            self.docs.get(from).path.as_deref().and_then(Path::parent),
        ) else {
            return Err((
                SpecDiagnosticKind::UnresolvedRef,
                format!("`{file}` is a file reference; specs loaded from memory cannot follow it"),
            ));
        };
        let relative = percent_decode_str(file).decode_utf8_lossy().into_owned();
        let canonical = match trusted_path(
            &base.join(&relative),
            &options.root,
            options.allow_outside_workspace,
        ) {
            Ok(path) => path,
            Err(PathError::OutsideWorkspace) => {
                return Err((
                    SpecDiagnosticKind::RefOutsideWorkspace,
                    format!(
                        "`{file}` resolves outside the workspace and is not loaded without trust"
                    ),
                ));
            }
            Err(PathError::Missing(err)) => {
                return Err((
                    SpecDiagnosticKind::UnresolvedRef,
                    format!("cannot read `{file}`: {err}"),
                ));
            }
        };
        let id = match self
            .docs
            .docs
            .iter()
            .position(|d| d.path.as_deref() == Some(&canonical))
        {
            Some(idx) => DocumentId(idx),
            None => self.read_referenced(&canonical, &relative)?,
        };
        self.docs.file_refs.insert((from, file.to_owned()), id);
        Ok(id)
    }

    fn read_referenced(
        &mut self,
        canonical: &Path,
        written: &str,
    ) -> Result<DocumentId, (SpecDiagnosticKind, String)> {
        if self.failed.contains(canonical) {
            return Err((
                SpecDiagnosticKind::UnresolvedRef,
                format!("`{written}` could not be loaded"),
            ));
        }
        let label = canonical.display().to_string();
        let result = std::fs::read(canonical)
            .map_err(|err| {
                SpecDiagnostic::error(
                    SpecDiagnosticKind::Unreadable,
                    &label,
                    None,
                    format!("cannot read {label}: {err}"),
                )
            })
            .and_then(|bytes| read_document(&bytes, Some(canonical), &label));
        match result {
            Ok(document) => {
                self.docs.docs.push(document);
                Ok(DocumentId(self.docs.docs.len() - 1))
            }
            Err(mut diagnostic) => {
                // The referenced file is broken, not the spec: everything else still works.
                diagnostic.severity = crate::diagnostic::Severity::Warning;
                self.diagnostics.push(diagnostic);
                self.failed.insert(canonical.to_path_buf());
                Err((
                    SpecDiagnosticKind::UnresolvedRef,
                    format!("`{written}` could not be loaded"),
                ))
            }
        }
    }
}

fn unresolved(reference: &str) -> (SpecDiagnosticKind, String) {
    (
        SpecDiagnosticKind::UnresolvedRef,
        format!("`{reference}` does not resolve"),
    )
}

/// Every `$ref` string with the pointer of the object that holds it.
fn collect_refs(value: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut path = Vec::new();
    walk(value, &mut path, &mut found);
    found
}

fn walk<'a>(value: &'a Value, path: &mut Vec<Segment<'a>>, found: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(reference)) = map.get("$ref") {
                found.push((pointer(path), reference.clone()));
            }
            for (key, item) in map {
                if item.is_object() || item.is_array() {
                    path.push(Segment::Key(key));
                    walk(item, path, found);
                    path.pop();
                }
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                if item.is_object() || item.is_array() {
                    path.push(Segment::Index(idx));
                    walk(item, path, found);
                    path.pop();
                }
            }
        }
        _ => {}
    }
}

fn pointer(path: &[Segment<'_>]) -> String {
    let mut out = String::new();
    for segment in path {
        match segment {
            Segment::Key(key) => crate::json_pointer::push_segment(&mut out, key),
            Segment::Index(idx) => crate::json_pointer::push_segment(&mut out, &idx.to_string()),
        }
    }
    out
}
