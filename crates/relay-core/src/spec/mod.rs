//! `OpenAPI` and Swagger specs as a knowledge layer over `.http` files (concept §7).
//!
//! # Pipeline
//!
//! 1. [`detect`] lists spec files in a workspace by name and folder, checking
//!    only the root key ([`sniff`]).
//! 2. [`load_file`] (or [`load_bytes`] for a cached remote copy) parses JSON
//!    or YAML, reads every local file a `$ref` names and builds the index.
//!    Problems that make the spec unusable are the error; everything else is
//!    a warning in [`Spec::diagnostics`].
//! 3. [`Spec::match_request`] maps a resolved request URL and method to an
//!    operation (see `matching.rs` for the rules).
//! 4. [`check_response`] validates a response against the documented schema
//!    (`validate.rs`, dialect rewrites in `translate.rs`); [`request_hints`],
//!    [`coverage`] and [`client_test_script`] build on the same match.
//!
//! # Formats
//!
//! `OpenAPI` 3.0 and 3.1, Swagger 2.0 converted into the same model (see
//! `swagger.rs`). JSON through `serde_json`, YAML 1.2 through `saphyr-parser`
//! (see `yaml.rs` for the scalar rules).
//!
//! # References
//!
//! `$ref`s are resolved inside the spec and to relative files. A file must
//! resolve inside [`LoadOptions::root`] unless
//! [`LoadOptions::allow_outside_workspace`] is set (decision D12); URLs are
//! never fetched. Structural references (path items, parameters, request
//! bodies, responses, examples) are followed while indexing. Schemas are
//! kept as written: [`Spec::resolve_schema`] follows one, and
//! [`Spec::bundle_schema`] produces a self-contained JSON Schema for a validator.
//!
//! # Positions
//!
//! Keys up to five levels deep get file and line, which covers operations
//! (`/paths/{path}/{method}`), responses, component schemas and their
//! properties. Deeper nodes report the line of their nearest recorded ancestor.

mod check;
mod client_test;
mod coverage;
mod describe;
mod detect;
mod diagnostic;
mod hints;
mod index;
mod json_lines;
mod load;
mod matching;
mod model;
mod refs;
mod source;
mod swagger;
mod translate;
mod validate;
mod validators;
mod yaml;

use serde_json::Value;

pub use check::{Deviation, MatchedOperation, SchemaCheck, SchemaOutcome};
pub use client_test::{InsertError, TextEdit, client_test_script, insert_response_check};
pub use coverage::{
    COVERAGE_SCHEMA_VERSION, Coverage, CoverageRequest, OperationCoverage, coverage,
    coverage_requests, template_url,
};
pub use detect::{SpecFile, SpecKind, SpecRoot, detect, sniff};
pub use diagnostic::{SourceLocation, SpecDiagnostic, SpecDiagnosticKind};
pub use hints::{SpecHint, request_hints};
pub use load::{LoadOptions, load_bytes, load_file};
pub use matching::{OperationMatch, PathParam, SpecMatch};
pub use model::{
    DocumentId, Example, MediaType, Operation, Parameter, ParameterLocation, RequestBody,
    ResponseSpec, Schema, Server, ServerVariable, SpecVersion,
};
pub use refs::Resolved;
pub use source::SpecFormat;
pub use translate::Direction;
pub use validate::{MAX_DEVIATIONS, SCHEMA_BODY_LIMIT, check_response, check_response_redacted};

/// A loaded and indexed spec. Immutable; reload the file to pick up changes.
pub struct Spec {
    pub version: SpecVersion,
    pub title: Option<String>,
    /// `info.version`.
    pub api_version: Option<String>,
    pub description: Option<String>,
    /// Top-level servers; operations with their own list carry it in [`Operation::servers`].
    pub servers: Vec<Server>,
    /// In spec order: paths as written, methods as written under each path.
    pub operations: Vec<Operation>,
    /// Warnings: unresolved references, skipped parts, unreadable referenced files.
    pub diagnostics: Vec<SpecDiagnostic>,
    docs: refs::Documents,
    matcher: matching::Matcher,
    /// Compiled response and request body validators, reused for the lifetime of the spec.
    validators: validators::Validators,
}

impl std::fmt::Debug for Spec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spec")
            .field("version", &self.version)
            .field("title", &self.title)
            .field("operations", &self.operations.len())
            .field("documents", &self.docs.docs.len())
            .finish_non_exhaustive()
    }
}

impl Spec {
    /// The operation a request goes to. `url` is the resolved request URL
    /// (absolute, `host:port/path` or a bare path); `method` is matched case-insensitively.
    #[must_use]
    pub fn match_request(&self, method: &str, url: &str) -> SpecMatch {
        self.matcher.find(method, url)
    }

    /// The operation with this `operationId`.
    #[must_use]
    pub fn operation_by_id(&self, operation_id: &str) -> Option<&Operation> {
        self.operations
            .iter()
            .find(|op| op.operation_id.as_deref() == Some(operation_id))
    }

    /// The spec file and every file a `$ref` loaded, as `(id, label)`.
    pub fn documents(&self) -> impl Iterator<Item = (DocumentId, &str)> {
        self.docs
            .docs
            .iter()
            .enumerate()
            .map(|(idx, doc)| (DocumentId(idx), doc.label.as_str()))
    }

    /// The whole parsed document, e.g. to register it with a JSON Schema
    /// validator as the resource `$ref`s point into.
    #[must_use]
    pub fn document(&self, id: DocumentId) -> Option<&Value> {
        self.docs.docs.get(id.0).map(|doc| &doc.value)
    }

    /// Follows `reference` as written in document `from`.
    #[must_use]
    pub fn resolve_ref(&self, from: DocumentId, reference: &str) -> Option<Resolved<'_>> {
        self.docs.resolve(from, reference)
    }

    /// The schema a `$ref` chain ends at, with its own document, pointer and
    /// line; a schema that is no reference comes back unchanged. Stops at
    /// cycles and unresolved references.
    #[must_use]
    pub fn resolve_schema(&self, schema: &Schema) -> Schema {
        let (document, pointer, value) =
            self.docs
                .follow(schema.document, schema.pointer.clone(), &schema.value);
        // `follow` hands back the input when there was nothing to follow.
        if std::ptr::eq(value, &raw const schema.value) {
            return schema.clone();
        }
        Schema {
            value: value.clone(),
            location: self.docs.location(document, &pointer),
            document,
            pointer,
        }
    }

    /// A self-contained copy of `schema`: every reachable `$ref`, across
    /// files, is rewritten to `#/$defs/<name>` and its target copied under
    /// `$defs`, so recursive schemas stay finite. References that do not
    /// resolve stay as written. The dialect is unchanged (see [`Schema`]).
    #[must_use]
    pub fn bundle_schema(&self, schema: &Schema) -> Value {
        self.docs.bundle(schema.document, &schema.value)
    }

    /// File and line of a JSON pointer in a document, or of its nearest
    /// ancestor with a recorded line; for hover links into schemas.
    #[must_use]
    pub fn location(&self, document: DocumentId, pointer: &str) -> Option<SourceLocation> {
        self.docs.location(document, pointer)
    }
}
