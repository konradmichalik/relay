//! The index: one shape for `OpenAPI` 3.0, 3.1 and Swagger 2.0.

use serde::Serialize;
use serde_json::Value;

use super::diagnostic::SourceLocation;

/// Index of a loaded document (the spec file, or a file a `$ref` points to) in [`super::Spec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct DocumentId(pub(crate) usize);

impl DocumentId {
    /// The spec file itself.
    pub const ROOT: Self = Self(0);
}

/// The dialect the spec was written in. Swagger 2.0 is converted into the same
/// model; its schemas keep their Swagger form (see [`Schema`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecVersion {
    Swagger2,
    OpenApi30,
    OpenApi31,
}

/// A JSON Schema as written in the spec.
///
/// `value` is a copy of the schema object with its `$ref`s untouched. They
/// point into `document`, so resolve them with [`super::Spec::resolve_schema`]
/// or turn the schema into a self-contained one with
/// [`super::Spec::bundle_schema`]. The dialect follows [`SpecVersion`]:
/// `OpenAPI` 3.1 is JSON Schema 2020-12, `OpenAPI` 3.0 and Swagger 2.0 are the
/// extended Draft 4 subset (`nullable`, `discriminator`, no `type` arrays).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    pub value: Value,
    pub document: DocumentId,
    /// JSON pointer of `value` inside `document`; synthesised schemas
    /// (Swagger 2.0 parameters) carry the pointer of the parameter.
    pub pointer: String,
    pub location: Option<SourceLocation>,
}

impl Schema {
    /// The name of the component a `$ref` schema points to, such as `Book` for
    /// `#/components/schemas/Book`; for display ("matches 200 Book").
    #[must_use]
    pub fn ref_name(&self) -> Option<&str> {
        let reference = self.value.get("$ref")?.as_str()?;
        reference.rsplit('/').next().filter(|name| !name.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerVariable {
    pub name: String,
    pub default: String,
    #[serde(rename = "enum")]
    pub enum_values: Vec<String>,
    pub description: Option<String>,
}

/// An entry of `servers`. Swagger 2.0 gets one per scheme from `schemes`,
/// `host` and `basePath`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    /// As written, variables not expanded (`https://{region}.example.com/v1`).
    pub url: String,
    pub description: Option<String>,
    pub variables: Vec<ServerVariable>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ParameterLocation {
    Path,
    Query,
    Header,
    Cookie,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "in")]
    pub location: ParameterLocation,
    /// Always true for path parameters.
    pub required: bool,
    pub deprecated: bool,
    pub description: Option<String>,
    pub schema: Option<Schema>,
    /// `enum` of the schema, or of its array items, with one level of `$ref` followed.
    #[serde(rename = "enum")]
    pub enum_values: Vec<Value>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Example {
    /// The key in `examples`; `None` for a single `example`.
    pub name: Option<String>,
    pub summary: Option<String>,
    pub value: Value,
}

/// One media type of a request or response body.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaType {
    pub media_type: String,
    pub schema: Option<Schema>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestBody {
    pub required: bool,
    pub description: Option<String>,
    pub content: Vec<MediaType>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseSpec {
    /// `"200"`, a range such as `"2XX"`, or `"default"`, as written.
    pub status: String,
    pub description: Option<String>,
    pub content: Vec<MediaType>,
    pub location: Option<SourceLocation>,
}

impl ResponseSpec {
    /// Whether this entry documents `status`: exact code first, then the
    /// `NXX` range; `default` is left to [`Operation::response_for`].
    #[must_use]
    pub fn covers(&self, status: u16) -> bool {
        let code = status.to_string();
        if self.status == code {
            return true;
        }
        let bytes = self.status.as_bytes();
        bytes.len() == 3
            && bytes[1..].eq_ignore_ascii_case(b"XX")
            && code.as_bytes().first() == bytes.first()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    /// Upper case: `GET`, `POST`, ...
    pub method: String,
    /// The path template as written under `paths` (`/books/{id}`).
    pub path: String,
    pub operation_id: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub deprecated: bool,
    /// Path-level parameters merged in; operation-level ones win per name and location.
    pub parameters: Vec<Parameter>,
    pub request_body: Option<RequestBody>,
    pub responses: Vec<ResponseSpec>,
    /// Operation- or path-level `servers`; empty means [`super::Spec::servers`] apply.
    pub servers: Vec<Server>,
    /// The method key under the path, for "link to the spec line".
    pub location: Option<SourceLocation>,
}

impl Operation {
    /// The response documented for `status`: exact code, then range, then `default`.
    #[must_use]
    pub fn response_for(&self, status: u16) -> Option<&ResponseSpec> {
        let code = status.to_string();
        self.responses
            .iter()
            .find(|r| r.status == code)
            .or_else(|| self.responses.iter().find(|r| r.covers(status)))
            .or_else(|| self.responses.iter().find(|r| r.status == "default"))
    }

    /// "GET /books/{id}" plus the summary when there is one, for headers and completion.
    #[must_use]
    pub fn label(&self) -> String {
        match &self.summary {
            Some(summary) => format!("{} {} · {summary}", self.method, self.path),
            None => format!("{} {}", self.method, self.path),
        }
    }
}
