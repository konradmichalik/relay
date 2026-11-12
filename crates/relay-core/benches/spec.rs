//! Indexing a synthetic 5 MB spec (concept §7.6: < 300 ms for 5 MB),
//! matching one request against it and validating one response. Results in `docs/benchmarks.md`.

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use relay_core::spec::{SchemaOutcome, Spec, check_response, load_bytes};
use serde_json::{Map, Value, json};

const TARGET_BYTES: usize = 5_000_000;

fn path_item(i: usize) -> Value {
    json!({
        "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
        "get": {
            "operationId": format!("getResource{i}"),
            "summary": format!("Get resource {i}"),
            "description": "Returns one resource of the synthetic catalog with all of its fields.",
            "tags": [format!("group{}", i % 20)],
            "parameters": [
                {"name": "expand", "in": "query", "schema": {"type": "string", "enum": ["owner", "history", "links"]}},
                {"$ref": "#/components/parameters/Limit"}
            ],
            "responses": {
                "200": {
                    "description": "The resource",
                    "content": {"application/json": {
                        "schema": {"$ref": format!("#/components/schemas/Resource{i}")},
                        "example": {"id": format!("r-{i}"), "name": "Example", "count": 3}
                    }}
                },
                "404": {"$ref": "#/components/responses/NotFound"}
            }
        },
        "put": {
            "operationId": format!("putResource{i}"),
            "requestBody": {"required": true, "content": {"application/json": {
                "schema": {"$ref": format!("#/components/schemas/Resource{i}")}
            }}},
            "responses": {"204": {"description": "Stored"}, "default": {"$ref": "#/components/responses/NotFound"}}
        }
    })
}

fn schema(i: usize) -> Value {
    let mut properties = Map::new();
    for field in 0..8 {
        properties.insert(
            format!("field{field}"),
            json!({"type": "string", "description": format!("Field {field} of resource {i}."), "maxLength": 200}),
        );
    }
    properties.insert(
        "owner".into(),
        json!({"$ref": "#/components/schemas/Owner"}),
    );
    json!({"type": "object", "required": ["field0"], "properties": properties})
}

fn spec(paths: usize) -> Value {
    let mut path_map = Map::new();
    let mut schemas = Map::new();
    for i in 0..paths {
        path_map.insert(
            format!("/group{}/resources{i}/{{id}}", i % 20),
            path_item(i),
        );
        schemas.insert(format!("Resource{i}"), schema(i));
    }
    schemas.insert(
        "Owner".into(),
        json!({"type": "object", "properties": {"name": {"type": "string"}}}),
    );
    json!({
        "openapi": "3.1.0",
        "info": {"title": "Synthetic", "version": "1"},
        "servers": [{"url": "https://{region}.api.example/v1", "variables": {"region": {"default": "eu", "enum": ["eu", "us"]}}}],
        "paths": path_map,
        "components": {
            "parameters": {"Limit": {"name": "limit", "in": "query", "schema": {"type": "integer"}}},
            "responses": {"NotFound": {"description": "Not found"}},
            "schemas": schemas
        }
    })
}

/// A rendering of about [`TARGET_BYTES`] and the number of paths in it.
fn five_mb(render: fn(&Value) -> String) -> (String, usize) {
    let sample = render(&spec(100)).len();
    let paths = (TARGET_BYTES * 100).div_ceil(sample);
    (render(&spec(paths)), paths)
}

/// Pretty JSON, the shape tools like springdoc emit.
fn json_text(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap()
}

fn yaml_text(value: &Value) -> String {
    let mut out = String::new();
    to_yaml(value, 0, &mut out);
    out
}

/// Block-style YAML with JSON-quoted strings, as YAML specs are usually written.
fn to_yaml(value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                let key = serde_json::to_string(key).unwrap();
                match item {
                    Value::Object(m) if !m.is_empty() => {
                        let _ = writeln!(out, "{pad}{key}:");
                        to_yaml(item, indent + 2, out);
                    }
                    Value::Array(a) if !a.is_empty() => {
                        let _ = writeln!(out, "{pad}{key}:");
                        to_yaml(item, indent, out);
                    }
                    _ => {
                        let _ = writeln!(out, "{pad}{key}: {item}");
                    }
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                if let Value::Object(_) = item {
                    let mut nested = String::new();
                    to_yaml(item, indent + 2, &mut nested);
                    let _ = write!(out, "{pad}- {}", &nested[indent + 2..]);
                } else {
                    let _ = writeln!(out, "{pad}- {item}");
                }
            }
        }
        other => {
            let _ = writeln!(out, "{pad}{other}");
        }
    }
}

fn check(spec: &Spec, paths: usize) {
    assert_eq!(spec.operations.len(), paths * 2);
    assert!(
        spec.diagnostics.is_empty(),
        "{:?}",
        spec.diagnostics.first()
    );
}

fn bench_spec(c: &mut Criterion) {
    let (json, paths) = five_mb(json_text);
    let (yaml, yaml_paths) = five_mb(yaml_text);
    eprintln!(
        "synthetic specs: JSON {} bytes with {} operations, YAML {} bytes with {} operations",
        json.len(),
        paths * 2,
        yaml.len(),
        yaml_paths * 2
    );
    check(&load_bytes(json.as_bytes(), "bench.json").unwrap(), paths);
    check(
        &load_bytes(yaml.as_bytes(), "bench.yaml").unwrap(),
        yaml_paths,
    );

    let mut group = c.benchmark_group("spec");
    group
        .sample_size(20)
        .measurement_time(Duration::from_secs(10));
    group.bench_function("index 5 MB JSON", |b| {
        b.iter(|| load_bytes(black_box(json.as_bytes()), "bench.json").unwrap());
    });
    group.bench_function("index 5 MB YAML", |b| {
        b.iter(|| load_bytes(black_box(yaml.as_bytes()), "bench.yaml").unwrap());
    });
    let spec = load_bytes(json.as_bytes(), "bench.json").unwrap();
    let url = format!(
        "https://us.api.example/v1/group7/resources{}/r-1?expand=owner",
        paths - 13
    );
    group.bench_function("match one request (5 MB spec)", |b| {
        b.iter(|| spec.match_request(black_box("GET"), black_box(&url)));
    });
    group.finish();
}

/// One response checked against a freshly loaded spec (the validator is compiled) and against
/// one that checked the same operation before (the cached validator is reused).
fn bench_validate(c: &mut Criterion) {
    let text = json_text(&spec(100));
    let url = "https://eu.api.example/v1/group7/resources7/r-1";
    let body = serde_json::to_vec(&json!({
        "field0": "a", "field1": "b", "field2": "c", "owner": {"name": "Owner"}
    }))
    .unwrap();
    let validate =
        |spec: &Spec| check_response(spec, "GET", url, 200, Some("application/json"), &body);
    let mut group = c.benchmark_group("spec");
    group.bench_function("validate one response, first of its operation", |b| {
        b.iter_batched(
            || load_bytes(text.as_bytes(), "bench.json").unwrap(),
            // Returning the spec keeps dropping it out of the measurement.
            |spec| {
                let check = validate(black_box(&spec));
                (spec, check)
            },
            BatchSize::LargeInput,
        );
    });
    let warm = load_bytes(text.as_bytes(), "bench.json").unwrap();
    assert_eq!(validate(&warm).outcome, SchemaOutcome::Matches);
    group.bench_function("validate one response, operation seen before", |b| {
        b.iter(|| validate(black_box(&warm)));
    });
    group.finish();
}

criterion_group!(benches, bench_spec, bench_validate);
criterion_main!(benches);
