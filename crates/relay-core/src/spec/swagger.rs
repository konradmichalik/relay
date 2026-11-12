//! Swagger 2.0 converted into the `OpenAPI` 3 shaped model.
//!
//! - `schemes`, `host` and `basePath` become one server per scheme (`https`
//!   when `schemes` is missing); without `host` the server is `basePath` alone.
//! - The `body` parameter becomes the request body, one media type per
//!   `consumes` entry (operation level, else global, else `application/json`).
//! - `formData` parameters become one object schema under
//!   `application/x-www-form-urlencoded`, or `multipart/form-data` when
//!   `consumes` names it or a parameter has `type: file`.
//! - Other parameters get a schema built from their own `type`, `format`,
//!   `items`, `enum` and limits.
//! - A response `schema` is listed once per `produces` entry, `examples` by media type.

use serde_json::{Map, Value};

use super::index::{
    Ctx, METHODS, Node, flag, merge_parameters, object_schema, parameter_location, tags, text,
};
use super::model::{
    Example, MediaType, Operation, Parameter, ParameterLocation, RequestBody, ResponseSpec, Schema,
    Server,
};

const SCHEMA_KEYS: [&str; 16] = [
    "type",
    "format",
    "items",
    "enum",
    "default",
    "maximum",
    "exclusiveMaximum",
    "minimum",
    "exclusiveMinimum",
    "maxLength",
    "minLength",
    "pattern",
    "maxItems",
    "minItems",
    "uniqueItems",
    "multipleOf",
];

const FORM: &str = "application/x-www-form-urlencoded";
const MULTIPART: &str = "multipart/form-data";
const JSON: &str = "application/json";

pub(crate) fn build(ctx: &mut Ctx<'_>) -> (Vec<Server>, Vec<Operation>) {
    let root = Node::root(ctx.docs);
    let servers = servers(root.value);
    let consumes = media_list(root.value, "consumes");
    let produces = media_list(root.value, "produces");
    let mut operations = Vec::new();
    let Some(paths) = root.child("paths") else {
        return (servers, operations);
    };
    for (path, item) in paths.entries() {
        let item = ctx.deref(item);
        if !item.value.is_object() {
            ctx.warn(&item, format!("path item `{path}` is not an object"));
            continue;
        }
        let shared = item
            .child("parameters")
            .map(|p| collect(ctx, &p))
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
                .map(|p| collect(ctx, &p))
                .unwrap_or_default();
            let op_consumes = media_list(op.value, "consumes");
            let op_produces = media_list(op.value, "produces");
            let consumes = if op_consumes.is_empty() {
                &consumes
            } else {
                &op_consumes
            };
            let produces = if op_produces.is_empty() {
                &produces
            } else {
                &op_produces
            };
            let params = Collected::merge(shared.clone(), own);
            operations.push(Operation {
                method: method.to_ascii_uppercase(),
                path: path.to_owned(),
                operation_id: text(op.value, "operationId"),
                summary: text(op.value, "summary"),
                description: text(op.value, "description"),
                tags: tags(op.value),
                deprecated: flag(op.value, "deprecated"),
                request_body: params.request_body(ctx, consumes),
                parameters: params.plain,
                responses: op
                    .child("responses")
                    .map(|r| responses(ctx, &r, produces))
                    .unwrap_or_default(),
                servers: Vec::new(),
                location: ctx.location(&op),
            });
        }
    }
    (servers, operations)
}

fn servers(root: &Value) -> Vec<Server> {
    let base_path = text(root, "basePath").unwrap_or_default();
    let Some(host) = text(root, "host") else {
        return vec![server(if base_path.is_empty() {
            "/".to_owned()
        } else {
            base_path
        })];
    };
    let mut schemes = media_list(root, "schemes");
    if schemes.is_empty() {
        schemes.push("https".to_owned());
    }
    schemes
        .into_iter()
        .map(|scheme| server(format!("{scheme}://{host}{base_path}")))
        .collect()
}

fn server(url: String) -> Server {
    Server {
        url,
        description: None,
        variables: Vec::new(),
    }
}

fn media_list(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The parameters of one level, split by where Swagger 2.0 puts them.
#[derive(Clone, Default)]
struct Collected<'d> {
    plain: Vec<Parameter>,
    body: Option<Node<'d>>,
    form: Vec<Node<'d>>,
}

impl<'d> Collected<'d> {
    fn merge(path_level: Self, own: Self) -> Self {
        let own_form: Vec<&str> = own.form.iter().filter_map(|n| name(n.value)).collect();
        let mut form: Vec<Node<'d>> = path_level
            .form
            .into_iter()
            .filter(|n| name(n.value).is_none_or(|name| !own_form.contains(&name)))
            .collect();
        form.extend(own.form);
        Self {
            plain: merge_parameters(path_level.plain, own.plain),
            body: own.body.or(path_level.body),
            form,
        }
    }

    fn request_body(&self, ctx: &Ctx<'d>, consumes: &[String]) -> Option<RequestBody> {
        if let Some(body) = &self.body {
            let media_types: Vec<String> = if consumes.is_empty() {
                vec![JSON.to_owned()]
            } else {
                consumes.to_vec()
            };
            let schema = body.child("schema").map(|s| ctx.schema(&s));
            return Some(RequestBody {
                required: flag(body.value, "required"),
                description: text(body.value, "description"),
                content: media_types
                    .into_iter()
                    .map(|media_type| MediaType {
                        media_type,
                        schema: schema.clone(),
                        examples: Vec::new(),
                    })
                    .collect(),
            });
        }
        let first = self.form.first()?;
        let multipart = consumes.iter().any(|c| c == MULTIPART)
            || self
                .form
                .iter()
                .any(|p| p.value.get("type").and_then(Value::as_str) == Some("file"));
        let mut properties = Map::new();
        let mut required = Vec::new();
        for param in &self.form {
            let Some(name) = name(param.value) else {
                continue;
            };
            properties.insert(name.to_owned(), plain_schema(param.value));
            if flag(param.value, "required") {
                required.push(Value::String(name.to_owned()));
            }
        }
        Some(RequestBody {
            required: !required.is_empty(),
            description: None,
            content: vec![MediaType {
                media_type: if multipart { MULTIPART } else { FORM }.to_owned(),
                schema: Some(Schema {
                    value: object_schema(properties, required),
                    document: first.doc,
                    pointer: first.pointer.clone(),
                    location: ctx.location(first),
                }),
                examples: Vec::new(),
            }],
        })
    }
}

fn name(value: &Value) -> Option<&str> {
    value.get("name").and_then(Value::as_str)
}

fn collect<'d>(ctx: &mut Ctx<'d>, node: &Node<'d>) -> Collected<'d> {
    let mut collected = Collected::default();
    for item in node.items() {
        let param = ctx.deref(item);
        match param.value.get("in").and_then(Value::as_str) {
            Some("body") => collected.body = Some(param),
            Some("formData") => collected.form.push(param),
            Some(other) => {
                let (Some(location), Some(name)) = (parameter_location(other), name(param.value))
                else {
                    ctx.warn(&param, "parameter without a valid `name` and `in`");
                    continue;
                };
                collected
                    .plain
                    .push(plain_parameter(ctx, &param, location, name));
            }
            None => ctx.warn(&param, "parameter without `in`"),
        }
    }
    collected
}

fn plain_parameter(
    ctx: &Ctx<'_>,
    param: &Node<'_>,
    location: ParameterLocation,
    name: &str,
) -> Parameter {
    let schema = plain_schema(param.value);
    let enum_values = schema
        .get("enum")
        .or_else(|| schema.get("items").and_then(|i| i.get("enum")))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Parameter {
        name: name.to_owned(),
        location,
        required: location == ParameterLocation::Path || flag(param.value, "required"),
        deprecated: false,
        description: text(param.value, "description"),
        enum_values,
        schema: Some(Schema {
            value: schema,
            document: param.doc,
            pointer: param.pointer.clone(),
            location: ctx.location(param),
        }),
        examples: param
            .value
            .get("x-example")
            .map(|value| Example {
                name: None,
                summary: None,
                value: value.clone(),
            })
            .into_iter()
            .collect(),
    }
}

/// The schema keywords a non-body Swagger 2.0 parameter carries itself.
fn plain_schema(param: &Value) -> Value {
    let mut schema = Map::new();
    for key in SCHEMA_KEYS {
        if let Some(value) = param.get(key) {
            schema.insert(key.to_owned(), value.clone());
        }
    }
    Value::Object(schema)
}

fn responses(ctx: &Ctx<'_>, node: &Node<'_>, produces: &[String]) -> Vec<ResponseSpec> {
    let produces: Vec<String> = if produces.is_empty() {
        vec![JSON.to_owned()]
    } else {
        produces.to_vec()
    };
    node.entries()
        .into_iter()
        .filter(|(status, _)| !status.starts_with("x-"))
        .map(|(status, response)| {
            let location = ctx.location(&response);
            let response = ctx.deref(response);
            let schema = response.child("schema").map(|s| ctx.schema(&s));
            let examples = response.value.get("examples").and_then(Value::as_object);
            let mut media: Vec<String> = produces.clone();
            if let Some(examples) = examples {
                media.extend(examples.keys().filter(|k| !produces.contains(k)).cloned());
            }
            let content = if schema.is_none() && examples.is_none() {
                Vec::new()
            } else {
                media
                    .into_iter()
                    .map(|media_type| MediaType {
                        examples: examples
                            .and_then(|e| e.get(&media_type))
                            .map(|value| Example {
                                name: None,
                                summary: None,
                                value: value.clone(),
                            })
                            .into_iter()
                            .collect(),
                        schema: schema.clone(),
                        media_type,
                    })
                    .collect()
            };
            ResponseSpec {
                status: status.to_owned(),
                description: text(response.value, "description"),
                content,
                location,
            }
        })
        .collect()
}
