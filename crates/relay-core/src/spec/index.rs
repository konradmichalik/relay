//! Builds the [`Operation`] index from loaded documents. `OpenAPI` 3.x lives
//! here together with the helpers both dialects share; Swagger 2.0 is in
//! `swagger.rs`.

use serde_json::{Map, Value};

use super::Spec;
use super::diagnostic::{SpecDiagnostic, SpecDiagnosticKind};
use super::matching::Matcher;
use super::model::{
    DocumentId, Example, MediaType, Operation, Parameter, ParameterLocation, RequestBody,
    ResponseSpec, Schema, Server, ServerVariable, SpecVersion,
};
use super::refs::Documents;
use super::swagger;
use crate::json_pointer::push_segment;

pub(crate) const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

pub(crate) fn build(
    docs: Documents,
    mut diagnostics: Vec<SpecDiagnostic>,
) -> Result<Spec, SpecDiagnostic> {
    let version = version(&docs)?;
    let root = &docs.get(DocumentId::ROOT).value;
    let info = root.get("info");
    let title = info.and_then(|i| text(i, "title"));
    let api_version = info.and_then(|i| scalar_text(i.get("version")));
    let description = info.and_then(|i| text(i, "description"));
    let mut ctx = Ctx {
        docs: &docs,
        diagnostics: &mut diagnostics,
    };
    let (servers, operations) = match version {
        SpecVersion::Swagger2 => swagger::build(&mut ctx),
        SpecVersion::OpenApi30 | SpecVersion::OpenApi31 => openapi(&mut ctx),
    };
    let matcher = Matcher::new(&servers, &operations);
    Ok(Spec {
        version,
        title,
        api_version,
        description,
        servers,
        operations,
        diagnostics,
        docs,
        matcher,
        validators: super::validators::Validators::default(),
    })
}

fn version(docs: &Documents) -> Result<SpecVersion, SpecDiagnostic> {
    let label = docs.label(DocumentId::ROOT);
    let root = &docs.get(DocumentId::ROOT).value;
    let error = |kind, key: &str, message: String| {
        SpecDiagnostic::error(kind, label, docs.location(DocumentId::ROOT, key), message)
    };
    if let Some(version) = scalar_text(root.get("openapi")) {
        return match version.as_str() {
            v if v.starts_with("3.0") => Ok(SpecVersion::OpenApi30),
            v if v.starts_with("3.") => Ok(SpecVersion::OpenApi31),
            v => Err(error(
                SpecDiagnosticKind::UnsupportedVersion,
                "/openapi",
                format!("OpenAPI {v} is not supported; relay reads 3.0, 3.1 and Swagger 2.0"),
            )),
        };
    }
    if let Some(version) = scalar_text(root.get("swagger")) {
        return if version == "2.0" || version == "2" {
            Ok(SpecVersion::Swagger2)
        } else {
            Err(error(
                SpecDiagnosticKind::UnsupportedVersion,
                "/swagger",
                format!("Swagger {version} is not supported; relay reads 2.0"),
            ))
        };
    }
    Err(error(
        SpecDiagnosticKind::NotASpec,
        "",
        "no `openapi` or `swagger` key at the root".to_owned(),
    ))
}

/// Shared state of one indexing pass.
pub(crate) struct Ctx<'d> {
    pub docs: &'d Documents,
    pub diagnostics: &'d mut Vec<SpecDiagnostic>,
}

/// A node of a document together with where it sits.
#[derive(Clone)]
pub(crate) struct Node<'d> {
    pub doc: DocumentId,
    pub pointer: String,
    pub value: &'d Value,
}

impl<'d> Node<'d> {
    pub fn root(docs: &'d Documents) -> Self {
        Self {
            doc: DocumentId::ROOT,
            pointer: String::new(),
            value: &docs.get(DocumentId::ROOT).value,
        }
    }

    /// The child `key`, if present.
    pub fn child(&self, key: &str) -> Option<Self> {
        let value = self.value.get(key)?;
        let mut pointer = self.pointer.clone();
        push_segment(&mut pointer, key);
        Some(Self {
            doc: self.doc,
            pointer,
            value,
        })
    }

    pub fn index(&self, idx: usize) -> Option<Self> {
        let value = self.value.get(idx)?;
        let mut pointer = self.pointer.clone();
        push_segment(&mut pointer, &idx.to_string());
        Some(Self {
            doc: self.doc,
            pointer,
            value,
        })
    }

    /// `(key, child)` for every entry of an object.
    pub fn entries(&self) -> Vec<(&'d str, Self)> {
        let Some(map) = self.value.as_object() else {
            return Vec::new();
        };
        map.iter()
            .map(|(key, value)| {
                let mut pointer = self.pointer.clone();
                push_segment(&mut pointer, key);
                (
                    key.as_str(),
                    Self {
                        doc: self.doc,
                        pointer,
                        value,
                    },
                )
            })
            .collect()
    }

    pub fn items(&self) -> Vec<Self> {
        let len = self.value.as_array().map_or(0, Vec::len);
        (0..len).filter_map(|idx| self.index(idx)).collect()
    }
}

impl<'d> Ctx<'d> {
    /// Follows reference objects (parameters, responses, path items, ...).
    pub fn deref(&self, node: Node<'d>) -> Node<'d> {
        let (doc, pointer, value) = self.docs.follow(node.doc, node.pointer, node.value);
        Node {
            doc,
            pointer,
            value,
        }
    }

    pub fn location(&self, node: &Node<'_>) -> Option<super::diagnostic::SourceLocation> {
        self.docs.location(node.doc, &node.pointer)
    }

    /// The schema at `node`; a `$ref` keeps its value but takes the line of its target.
    pub fn schema(&self, node: &Node<'d>) -> Schema {
        let target = self.deref(node.clone());
        Schema {
            value: node.value.clone(),
            document: node.doc,
            pointer: node.pointer.clone(),
            location: self.location(&target),
        }
    }

    pub fn warn(&mut self, node: &Node<'_>, message: impl Into<String>) {
        let label = self.docs.label(node.doc).to_owned();
        let location = self.location(node);
        self.diagnostics.push(SpecDiagnostic::warning(
            SpecDiagnosticKind::InvalidStructure,
            &label,
            location,
            message,
        ));
    }

    /// `enum` of a schema, or of its array items, following `$ref`s.
    pub fn enum_values(&self, schema: &Node<'d>) -> Vec<Value> {
        let schema = self.deref(schema.clone());
        if let Some(Value::Array(values)) = schema.value.get("enum") {
            return values.clone();
        }
        schema
            .child("items")
            .map(|items| self.deref(items))
            .and_then(|items| items.value.get("enum").and_then(Value::as_array).cloned())
            .unwrap_or_default()
    }

    /// `example` plus the entries of `examples` (`OpenAPI` 3 example objects, `$ref`s followed).
    pub fn examples(&self, node: &Node<'d>) -> Vec<Example> {
        let mut examples = Vec::new();
        if let Some(example) = node.value.get("example") {
            examples.push(Example {
                name: None,
                summary: None,
                value: example.clone(),
            });
        }
        if let Some(map) = node.child("examples") {
            for (name, entry) in map.entries() {
                let entry = self.deref(entry);
                if let Some(value) = entry.value.get("value") {
                    examples.push(Example {
                        name: Some(name.to_owned()),
                        summary: text(entry.value, "summary"),
                        value: value.clone(),
                    });
                }
            }
        }
        examples
    }
}

pub(crate) fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Strings as they are, numbers as written (`openapi: 3.1` in YAML is a number).
pub(crate) fn scalar_text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub(crate) fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn tags(value: &Value) -> Vec<String> {
    value
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parameter_location(name: &str) -> Option<ParameterLocation> {
    match name {
        "path" => Some(ParameterLocation::Path),
        "query" => Some(ParameterLocation::Query),
        "header" => Some(ParameterLocation::Header),
        "cookie" => Some(ParameterLocation::Cookie),
        _ => None,
    }
}

/// Path-level parameters first, replaced by operation-level ones with the same name and location.
pub(crate) fn merge_parameters(path_level: Vec<Parameter>, own: Vec<Parameter>) -> Vec<Parameter> {
    let mut merged: Vec<Parameter> = path_level
        .into_iter()
        .filter(|p| {
            !own.iter()
                .any(|o| o.name == p.name && o.location == p.location)
        })
        .collect();
    merged.extend(own);
    merged
}

fn openapi(ctx: &mut Ctx<'_>) -> (Vec<Server>, Vec<Operation>) {
    let root = Node::root(ctx.docs);
    let servers = root
        .child("servers")
        .map(|s| server_list(&s))
        .unwrap_or_default();
    let mut operations = Vec::new();
    let Some(paths) = root.child("paths") else {
        return (servers, operations);
    };
    if !paths.value.is_object() {
        ctx.warn(&paths, "`paths` is not an object");
        return (servers, operations);
    }
    for (path, item) in paths.entries() {
        let item = ctx.deref(item);
        if !item.value.is_object() {
            ctx.warn(&item, format!("path item `{path}` is not an object"));
            continue;
        }
        let shared = item
            .child("parameters")
            .map(|p| parameters(ctx, &p))
            .unwrap_or_default();
        let path_servers = item
            .child("servers")
            .map(|s| server_list(&s))
            .unwrap_or_default();
        for (method, op) in item.entries() {
            if !METHODS.contains(&method) {
                continue;
            }
            if !op.value.is_object() {
                ctx.warn(&op, format!("operation `{method} {path}` is not an object"));
                continue;
            }
            let own = op
                .child("parameters")
                .map(|p| parameters(ctx, &p))
                .unwrap_or_default();
            let op_servers = op
                .child("servers")
                .map(|s| server_list(&s))
                .unwrap_or_default();
            operations.push(Operation {
                method: method.to_ascii_uppercase(),
                path: path.to_owned(),
                operation_id: text(op.value, "operationId"),
                summary: text(op.value, "summary"),
                description: text(op.value, "description"),
                tags: tags(op.value),
                deprecated: flag(op.value, "deprecated"),
                parameters: merge_parameters(shared.clone(), own),
                request_body: op.child("requestBody").map(|b| request_body(ctx, b)),
                responses: op
                    .child("responses")
                    .map(|r| responses(ctx, &r))
                    .unwrap_or_default(),
                servers: if op_servers.is_empty() {
                    path_servers.clone()
                } else {
                    op_servers
                },
                location: ctx.location(&op),
            });
        }
    }
    (servers, operations)
}

pub(crate) fn server_list(node: &Node<'_>) -> Vec<Server> {
    node.items()
        .into_iter()
        .filter_map(|server| {
            let url = text(server.value, "url")?;
            let variables = server
                .child("variables")
                .map(|vars| {
                    vars.entries()
                        .into_iter()
                        .map(|(name, var)| server_variable(name, var.value))
                        .collect()
                })
                .unwrap_or_default();
            Some(Server {
                url,
                description: text(server.value, "description"),
                variables,
            })
        })
        .collect()
}

fn server_variable(name: &str, value: &Value) -> ServerVariable {
    ServerVariable {
        name: name.to_owned(),
        default: scalar_text(value.get("default")).unwrap_or_default(),
        enum_values: value
            .get("enum")
            .and_then(Value::as_array)
            .map(|values| values.iter().filter_map(|v| scalar_text(Some(v))).collect())
            .unwrap_or_default(),
        description: text(value, "description"),
    }
}

fn parameters(ctx: &mut Ctx<'_>, node: &Node<'_>) -> Vec<Parameter> {
    let mut out = Vec::new();
    for item in node.items() {
        let param = ctx.deref(item);
        let name = text(param.value, "name");
        let location = param
            .value
            .get("in")
            .and_then(Value::as_str)
            .and_then(parameter_location);
        let (Some(name), Some(location)) = (name, location) else {
            ctx.warn(&param, "parameter without a valid `name` and `in`");
            continue;
        };
        // `content` is the alternative to `schema` for complex parameters.
        let schema_node = param.child("schema").or_else(|| {
            param
                .child("content")
                .and_then(|c| c.entries().into_iter().next())
                .and_then(|(_, media)| media.child("schema"))
        });
        out.push(Parameter {
            required: location == ParameterLocation::Path || flag(param.value, "required"),
            deprecated: flag(param.value, "deprecated"),
            description: text(param.value, "description"),
            enum_values: schema_node
                .as_ref()
                .map(|s| ctx.enum_values(s))
                .unwrap_or_default(),
            schema: schema_node.as_ref().map(|s| ctx.schema(s)),
            examples: ctx.examples(&param),
            name,
            location,
        });
    }
    out
}

fn request_body(ctx: &Ctx<'_>, node: Node<'_>) -> RequestBody {
    let body = ctx.deref(node);
    RequestBody {
        required: flag(body.value, "required"),
        description: text(body.value, "description"),
        content: body
            .child("content")
            .map(|c| content(ctx, &c))
            .unwrap_or_default(),
    }
}

fn content(ctx: &Ctx<'_>, node: &Node<'_>) -> Vec<MediaType> {
    node.entries()
        .into_iter()
        .map(|(media_type, media)| MediaType {
            media_type: media_type.to_owned(),
            schema: media.child("schema").map(|s| ctx.schema(&s)),
            examples: ctx.examples(&media),
        })
        .collect()
}

fn responses(ctx: &Ctx<'_>, node: &Node<'_>) -> Vec<ResponseSpec> {
    node.entries()
        .into_iter()
        .filter(|(status, _)| !status.starts_with("x-"))
        .map(|(status, response)| {
            let location = ctx.location(&response);
            let response = ctx.deref(response);
            ResponseSpec {
                status: status.to_owned(),
                description: text(response.value, "description"),
                content: response
                    .child("content")
                    .map(|c| content(ctx, &c))
                    .unwrap_or_default(),
                location,
            }
        })
        .collect()
}

/// An object schema with these properties, for Swagger 2.0 form parameters.
pub(crate) fn object_schema(properties: Map<String, Value>, required: Vec<Value>) -> Value {
    let mut schema = Map::new();
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("properties".into(), Value::Object(properties));
    if !required.is_empty() {
        schema.insert("required".into(), Value::Array(required));
    }
    Value::Object(schema)
}
