//! Loading and indexing the synthetic specs under `fixtures/spec`.

use std::path::{Path, PathBuf};

use relay_core::Severity;
use relay_core::spec::{
    DocumentId, LoadOptions, ParameterLocation, Spec, SpecDiagnosticKind, SpecVersion, load_bytes,
    load_file,
};
use serde_json::{Value, json};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/spec")
}

fn load(relative: &str) -> Spec {
    let root = fixtures();
    load_file(&root.join(relative), &LoadOptions::new(&root)).unwrap()
}

/// 1-based line of the first line equal to `needle` (trimmed) in a fixture file.
fn line_of(relative: &str, needle: &str) -> usize {
    let text = std::fs::read_to_string(fixtures().join(relative)).unwrap();
    text.lines().position(|l| l.trim() == needle).unwrap() + 1
}

fn op<'a>(spec: &'a Spec, id: &str) -> &'a relay_core::spec::Operation {
    spec.operation_by_id(id).unwrap()
}

#[test]
fn bookshelf_indexes_every_operation() {
    let spec = load("bookshelf/openapi.yaml");
    assert_eq!(spec.version, SpecVersion::OpenApi31);
    assert_eq!(spec.title.as_deref(), Some("Bookshelf API"));
    assert_eq!(spec.api_version.as_deref(), Some("1.4.0"));
    assert!(spec.diagnostics.is_empty(), "{:?}", spec.diagnostics);
    assert_eq!(spec.operations.len(), 18);
    let first: Vec<String> = spec.operations[..3]
        .iter()
        .map(relay_core::spec::Operation::label)
        .collect();
    assert_eq!(
        first,
        [
            "GET /health · Health check",
            "POST /auth/login · Sign in",
            "GET /auth/session · Current session"
        ]
    );
    assert_eq!(spec.servers.len(), 2);
    let region = &spec.servers[0].variables[0];
    assert_eq!(
        (region.name.as_str(), region.default.as_str()),
        ("region", "eu")
    );
    assert_eq!(region.enum_values, ["eu", "us"]);
    assert_eq!(
        spec.documents().count(),
        2,
        "openapi.yaml and schemas/book.yaml"
    );
}

#[test]
fn operation_details_follow_references() {
    let spec = load("bookshelf/openapi.yaml");
    let get_book = op(&spec, "getBook");
    assert_eq!(
        (get_book.method.as_str(), get_book.path.as_str()),
        ("GET", "/catalog/books/{bookId}")
    );
    assert_eq!(get_book.tags, ["catalog"]);
    let location = get_book.location.as_ref().unwrap();
    assert_eq!(
        location.line,
        line_of("bookshelf/openapi.yaml", "operationId: getBook") - 1
    );
    assert!(location.source.ends_with("openapi.yaml"));

    let param = &get_book.parameters[0];
    assert_eq!(
        (param.name.as_str(), param.location),
        ("bookId", ParameterLocation::Path)
    );
    assert!(param.required);
    let schema = param.schema.as_ref().unwrap();
    assert_eq!(schema.value["pattern"], "^b-[0-9]+$");

    let statuses: Vec<&str> = get_book
        .responses
        .iter()
        .map(|r| r.status.as_str())
        .collect();
    assert_eq!(statuses, ["200", "404", "default"]);
    let ok = &get_book.responses[0];
    assert_eq!(ok.content[0].media_type, "application/json");
    assert_eq!(
        ok.content[0].schema.as_ref().unwrap().ref_name(),
        Some("Book")
    );
    let example = &ok.content[0].examples[0];
    assert_eq!(example.name.as_deref(), Some("lighthouse"));
    assert_eq!(example.value["id"], "b-1042");
    let problem = &get_book.responses[1];
    assert_eq!(problem.description.as_deref(), Some("Problem details"));
    assert_eq!(problem.content[0].media_type, "application/problem+json");
}

#[test]
fn parameters_merge_and_carry_enums() {
    let spec = load("bookshelf/openapi.yaml");
    let loans = op(&spec, "listLoans");
    assert_eq!(
        loans.parameters[0].enum_values,
        [json!("open"), json!("returned"), json!("overdue")]
    );
    let authors = op(&spec, "listAuthors");
    assert_eq!(
        authors.parameters[0].enum_values,
        [json!("family"), json!("given")]
    );
    let books = op(&spec, "listBooks");
    let names: Vec<&str> = books.parameters.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["limit", "page", "id"]);
    assert_eq!(
        books.parameters[0].description.as_deref(),
        Some("Page size")
    );
    assert!(!books.parameters[0].required);
    let session = op(&spec, "getSession");
    assert_eq!(session.parameters[0].location, ParameterLocation::Header);
    assert!(op(&spec, "extendLoan").deprecated);
}

#[test]
fn request_body_and_response_lookup() {
    let spec = load("bookshelf/openapi.yaml");
    let login = op(&spec, "login");
    let body = login.request_body.as_ref().unwrap();
    assert!(body.required);
    assert_eq!(
        body.content[0].schema.as_ref().unwrap().ref_name(),
        Some("Credentials")
    );
    assert_eq!(body.content[0].examples[0].value["user"], "reader");

    let get_book = op(&spec, "getBook");
    assert_eq!(
        get_book.response_for(404).map(|r| r.status.as_str()),
        Some("404")
    );
    assert_eq!(
        get_book.response_for(500).map(|r| r.status.as_str()),
        Some("default")
    );
    let search = op(&spec, "search");
    assert_eq!(
        search.response_for(204).map(|r| r.status.as_str()),
        Some("2XX")
    );
    assert!(search.response_for(404).is_none());
}

#[test]
fn schemas_resolve_across_files_with_lines() {
    let spec = load("bookshelf/openapi.yaml");
    let schema = op(&spec, "getBook").responses[0].content[0]
        .schema
        .clone()
        .unwrap();
    assert_eq!(schema.document, DocumentId::ROOT);
    let location = schema.location.as_ref().unwrap();
    assert!(
        location.source.ends_with("book.yaml"),
        "a $ref takes the line of its target"
    );
    assert_eq!(location.line, 2);

    let book = spec.resolve_schema(&schema);
    assert_ne!(book.document, DocumentId::ROOT);
    assert_eq!(book.pointer, "/Book");
    assert_eq!(book.value["required"], json!(["id", "title"]));
    let author = spec.resolve_schema(&relay_core::spec::Schema {
        value: book.value["properties"]["author"].clone(),
        document: book.document,
        pointer: format!("{}/properties/author", book.pointer),
        location: None,
    });
    assert_eq!(
        author.document,
        DocumentId::ROOT,
        "book.yaml points back into the spec"
    );
    assert_eq!(author.pointer, "/components/schemas/Author");
    let line = line_of("bookshelf/openapi.yaml", "Author:");
    assert_eq!(author.location.unwrap().line, line);

    let resolved = spec
        .resolve_ref(DocumentId::ROOT, "#/components/schemas/Problem")
        .unwrap();
    assert_eq!(resolved.value["properties"]["status"]["type"], "integer");
    assert!(spec.resolve_ref(DocumentId::ROOT, "#/nope").is_none());
}

fn refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                if key == "$ref" {
                    out.push(item.as_str().unwrap_or_default().to_owned());
                }
                refs(item, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| refs(i, out)),
        _ => {}
    }
}

#[test]
fn bundled_schemas_are_self_contained_and_finite() {
    let spec = load("bookshelf/openapi.yaml");
    let loan = op(&spec, "getLoan").responses[0].content[0]
        .schema
        .clone()
        .unwrap();
    let bundled = spec.bundle_schema(&loan);
    let defs = bundled["$defs"].as_object().unwrap();
    let mut names: Vec<&str> = defs.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["Author", "Book", "Genre", "Loan"]);
    assert_eq!(bundled["allOf"][0]["$ref"], "#/$defs/Loan");
    let mut all = Vec::new();
    refs(&bundled, &mut all);
    for reference in &all {
        let name = reference.strip_prefix("#/$defs/").expect("rewritten");
        assert!(defs.contains_key(name), "{reference}");
    }
    assert_eq!(
        defs["Book"]["properties"]["author"]["$ref"],
        "#/$defs/Author"
    );
    assert_eq!(
        defs["Author"]["properties"]["books"]["items"]["$ref"],
        "#/$defs/Book"
    );
}

#[test]
fn swagger_2_converts_into_the_same_model() {
    let spec = load("swagger/swagger.json");
    assert_eq!(spec.version, SpecVersion::Swagger2);
    assert!(spec.diagnostics.is_empty(), "{:?}", spec.diagnostics);
    let urls: Vec<&str> = spec.servers.iter().map(|s| s.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://api.bookshelf.example/v0",
            "http://api.bookshelf.example/v0"
        ]
    );

    let list = op(&spec, "listBooks");
    assert_eq!(list.parameters[0].name, "limit");
    assert_eq!(
        list.parameters[0].schema.as_ref().unwrap().value,
        json!({"type": "integer", "maximum": 50, "default": 10})
    );
    assert_eq!(
        list.parameters[1].enum_values,
        [json!("fiction"), json!("poetry")]
    );
    let ok = &list.responses[0];
    assert_eq!(ok.content[0].media_type, "application/json");
    assert_eq!(ok.content[0].examples[0].value[0]["id"], "b-1042");

    let add = op(&spec, "addBook");
    let body = add.request_body.as_ref().unwrap();
    assert!(body.required);
    assert_eq!(
        body.content[0].schema.as_ref().unwrap().ref_name(),
        Some("Book")
    );
    let default = add.response_for(500).unwrap();
    assert_eq!(default.status, "default");
    let problem = spec.resolve_schema(default.content[0].schema.as_ref().unwrap());
    assert_eq!(problem.pointer, "/definitions/Problem");

    let get = op(&spec, "getBook");
    assert!(get.parameters[0].required, "path-level parameter merged in");
    assert_eq!(
        get.location.as_ref().unwrap().line,
        line_of("swagger/swagger.json", "\"operationId\": \"getBook\",") - 1
    );

    let upload = op(&spec, "uploadCover");
    let form = &upload.request_body.as_ref().unwrap().content[0];
    assert_eq!(form.media_type, "multipart/form-data");
    let schema = &form.schema.as_ref().unwrap().value;
    assert_eq!(schema["required"], json!(["image"]));
    assert_eq!(schema["properties"]["caption"]["type"], "string");
    assert_eq!(upload.parameters.len(), 1);

    let login = op(&spec, "login");
    let form = &login.request_body.as_ref().unwrap().content[0];
    assert_eq!(form.media_type, "application/x-www-form-urlencoded");
}

fn load_error(relative: &str) -> relay_core::spec::SpecDiagnostic {
    let root = fixtures();
    load_file(&root.join(relative), &LoadOptions::new(&root)).unwrap_err()
}

#[test]
fn broken_specs_are_diagnostics_with_lines() {
    let yaml = load_error("broken/invalid-yaml.yaml");
    assert_eq!(yaml.kind, SpecDiagnosticKind::InvalidSyntax);
    assert_eq!(yaml.kind.code(), "spec.invalid_syntax");
    let line = yaml.location.as_ref().unwrap().line;
    assert!((8..=9).contains(&line), "line {line}: {yaml}");

    let json = load_error("broken/invalid-json.json");
    assert_eq!(json.kind, SpecDiagnosticKind::InvalidSyntax);
    assert_eq!(json.location.as_ref().unwrap().line, 6, "{json}");
    assert!(json.to_string().contains("invalid-json.json:6:"), "{json}");

    let not_spec = load_error("broken/not-a-spec.yaml");
    assert_eq!(not_spec.kind, SpecDiagnosticKind::NotASpec);

    let future = load_error("broken/unsupported-version.yaml");
    assert_eq!(future.kind, SpecDiagnosticKind::UnsupportedVersion);
    assert_eq!(future.location.as_ref().unwrap().line, 1);

    let missing = load_error("broken/does-not-exist.yaml");
    assert_eq!(missing.kind, SpecDiagnosticKind::Unreadable);
    assert!(missing.location.is_none());
}

#[test]
fn broken_references_are_warnings() {
    let root = fixtures().join("broken");
    let spec = load_file(&root.join("bad-refs.yaml"), &LoadOptions::new(&root)).unwrap();
    assert_eq!(spec.operations.len(), 5);
    let mut kinds: Vec<&str> = spec.diagnostics.iter().map(|d| d.kind.code()).collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [
            "spec.invalid_syntax",
            "spec.ref_outside_workspace",
            "spec.remote_ref",
            "spec.unresolved_ref",
            "spec.unresolved_ref",
            "spec.unresolved_ref",
        ]
    );
    assert!(
        spec.diagnostics
            .iter()
            .all(|d| d.severity == Severity::Warning)
    );
    let missing = spec
        .diagnostics
        .iter()
        .find(|d| d.message.contains("#/components/schemas/Missing"))
        .unwrap();
    let line = missing.location.as_ref().unwrap().line;
    assert_eq!(line, 9, "nearest recorded ancestor: the `\"200\"` key");

    let trusted = LoadOptions {
        allow_outside_workspace: true,
        ..LoadOptions::new(&root)
    };
    let spec = load_file(&root.join("bad-refs.yaml"), &trusted).unwrap();
    assert!(
        spec.diagnostics
            .iter()
            .all(|d| d.kind != SpecDiagnosticKind::RefOutsideWorkspace)
    );
}

#[test]
fn bytes_load_without_following_files() {
    let text = std::fs::read(fixtures().join("bookshelf/openapi.yaml")).unwrap();
    let spec = load_bytes(&text, "https://bookshelf.example/openapi.yaml").unwrap();
    assert_eq!(spec.operations.len(), 18);
    assert!(!spec.diagnostics.is_empty());
    assert!(
        spec.diagnostics
            .iter()
            .all(|d| d.kind == SpecDiagnosticKind::UnresolvedRef)
    );
    assert_eq!(
        spec.diagnostics[0].source,
        "https://bookshelf.example/openapi.yaml"
    );

    let json = load_bytes(
        br#"{"swagger": "2.0", "paths": {"/a": {"get": {}}}}"#,
        "memory",
    )
    .unwrap();
    assert_eq!(json.operations[0].path, "/a");
    assert_eq!(json.servers[0].url, "/", "no host and no basePath");
}

#[test]
fn truncated_input_never_panics() {
    for file in ["bookshelf/openapi.yaml", "swagger/swagger.json"] {
        let text = std::fs::read(fixtures().join(file)).unwrap();
        for end in (0..text.len()).step_by(7) {
            let _ = load_bytes(&text[..end], file);
        }
    }
    for odd in [
        "",
        "~",
        "[]",
        "42",
        "openapi: [",
        "openapi: 3.0.0\npaths: 7",
        "openapi: 3.1.0\npaths:\n  /a: 1\n  /b:\n    get: 2\n    parameters: [1, {in: query}]",
    ] {
        let _ = load_bytes(odd.as_bytes(), "odd");
    }
    let spec = load_bytes(
        b"openapi: 3.1.0\npaths:\n  /a: 1\n  /b:\n    get: 2\n",
        "odd",
    )
    .unwrap();
    assert!(spec.operations.is_empty());
    assert_eq!(spec.diagnostics.len(), 2, "{:?}", spec.diagnostics);
}

#[test]
fn operation_parameters_replace_path_parameters() {
    let spec = load_bytes(
        b"openapi: 3.0.3\npaths:\n  /a/{id}:\n    parameters:\n      - {name: id, in: path, description: shared}\n      - {name: lang, in: header}\n    get:\n      parameters:\n        - {name: id, in: path, description: own}\n        - {name: id, in: query}\n",
        "inline.yaml",
    )
    .unwrap();
    assert_eq!(spec.version, SpecVersion::OpenApi30);
    let found: Vec<(&str, ParameterLocation, Option<&str>)> = spec.operations[0]
        .parameters
        .iter()
        .map(|p| (p.name.as_str(), p.location, p.description.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            ("lang", ParameterLocation::Header, None),
            ("id", ParameterLocation::Path, Some("own")),
            ("id", ParameterLocation::Query, None),
        ]
    );
}

#[test]
fn a_spec_can_move_off_the_ui_thread() {
    fn send_sync<T: Send + Sync + 'static>() {}
    send_sync::<Spec>();
    let spec = std::thread::spawn(|| load("bookshelf/openapi.yaml"))
        .join()
        .unwrap();
    assert_eq!(spec.operations.len(), 18);
}
