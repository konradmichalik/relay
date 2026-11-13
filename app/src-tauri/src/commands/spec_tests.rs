use super::*;
use crate::commands::settings::save_settings;
use crate::commands::spec_check;
use crate::dto_spec::{MatchResult, SpecState};
use crate::dto_wave3::WorkspaceSettings;
use crate::network::{NetworkSettings, ProxyMode};
use crate::settings;
use serde_json::json;
use std::path::PathBuf;
use std::sync::mpsc;

const BOOKS: &str = "openapi: 3.1.0
info: {title: Books, version: '1'}
servers: [{url: 'https://api.example.com/v1'}]
paths:
  /books:
    get: {summary: List books, responses: {'200': {description: ok}}}
  /books/{id}:
    parameters:
      - {name: id, in: path, required: true, schema: {type: integer}}
    get:
      summary: Get a book
      operationId: getBook
      parameters:
        - {name: fields, in: query, schema: {type: string, enum: [short, full]}}
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Book'}
components:
  schemas:
    Book:
      type: object
      required: [id]
      properties:
        id: {type: integer}
        title: {type: string}
";

const SHELF: &str = "openapi: 3.0.3
info: {title: Shelf, version: '2'}
paths:
  /v1/books:
    get: {summary: Books on the shelf, responses: {'200': {description: ok}}}
";

struct Fixture {
    _data: tempfile::TempDir,
    _root: tempfile::TempDir,
    root: PathBuf,
    state: AppState,
    workspace: Arc<WorkspaceState>,
}

fn fixture(files: &[(&str, &str)]) -> Fixture {
    let data = tempfile::tempdir().expect("data");
    let dir = tempfile::tempdir().expect("root");
    let root = dir.path().canonicalize().expect("canonical");
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }
    let state = AppState::new(data.path().to_path_buf());
    let workspace = state.switch_workspace(&root);
    Fixture {
        _data: data,
        _root: dir,
        root,
        state,
        workspace,
    }
}

fn load(workspace: &Arc<WorkspaceState>) {
    let (tx, rx) = mpsc::channel();
    spec_state::reindex(workspace, move || tx.send(()).expect("send"));
    rx.recv_timeout(Duration::from_secs(10)).expect("loaded");
}

fn query(root: &Path, text: &str) -> SpecMatchQuery {
    SpecMatchQuery {
        path: root.join("api.http").display().to_string(),
        text: text.to_owned(),
        environment: Some("local".to_owned()),
    }
}

#[test]
fn specs_load_off_the_ui_thread_and_an_invalid_one_reports_file_and_line() {
    let f = fixture(&[
        ("openapi.yaml", BOOKS),
        ("api/broken.yaml", "openapi: 3.1.0\npaths: [\n"),
    ]);
    assert!(!lock(&f.workspace.specs).started);

    load(&f.workspace);

    let overview = serde_json::to_value(lock(&f.workspace.specs).overview(&f.root)).expect("json");
    assert_eq!(overview["indexing"], json!(false));
    let specs = overview["specs"].as_array().expect("specs");
    let ids: Vec<_> = specs
        .iter()
        .map(|s| s["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, ["api/broken.yaml", "openapi.yaml"]);
    assert_eq!(specs[0]["state"], json!("invalid"));
    assert_eq!(
        specs[0]["problems"][0]["code"],
        json!("spec.invalid_syntax")
    );
    assert_eq!(specs[0]["problems"][0]["file"], json!("api/broken.yaml"));
    assert!(specs[0]["problems"][0]["line"].is_u64());
    assert_eq!(specs[1]["state"], json!("ready"));
    assert_eq!(specs[1]["version"], json!("openApi31"));
    assert_eq!(specs[1]["operationCount"], json!(2));
    assert_eq!(
        specs[1]["source"],
        json!({"kind": "file", "path": f.root.join("openapi.yaml").display().to_string(), "relative": "openapi.yaml"})
    );
    assert_eq!(
        overview["endpoints"][1],
        json!({"specId": "openapi.yaml", "method": "GET", "path": "/books/{id}", "summary": "Get a book", "operationId": "getBook", "deprecated": false})
    );
    // The invalid spec sorts first; the schema check gets the first one that loaded.
    let first = lock(&f.workspace.specs).first_ready().expect("ready spec");
    assert_eq!(first.operations.len(), 2);
}

#[test]
fn requests_match_with_the_environment_and_a_choice_settles_an_ambiguous_one() {
    let f = fixture(&[
        ("openapi.yaml", BOOKS),
        ("spec/shelf.yaml", SHELF),
        (
            "http-client.env.json",
            r#"{"local": {"host": "http://localhost:8080"}}"#,
        ),
        ("api.http", ""),
    ]);
    let text = "GET {{host}}/v1/books/7\n\n###\n# @name all\nGET {{host}}/v1/books\n\n###\nDELETE {{host}}/v1/books/7\n";
    assert!(
        match_in(&f.state, &query(&f.root, text))
            .expect("no specs")
            .is_empty()
    );
    load(&f.workspace);

    let first = match_in(&f.state, &query(&f.root, text)).expect("matched");
    choose_in(
        &f.state,
        OperationChoice {
            path: f.root.join("api.http").display().to_string(),
            key: "all".to_owned(),
            operation: Some(OperationRef {
                spec_id: "spec/shelf.yaml".to_owned(),
                method: "GET".to_owned(),
                path: "/v1/books".to_owned(),
            }),
        },
    )
    .expect("chosen");
    let second = match_in(&f.state, &query(&f.root, text)).expect("matched");

    let json = serde_json::to_value(&first).expect("json");
    assert_eq!(json[0]["kind"], json!("matched"));
    assert_eq!(json[0]["index"], json!(1));
    assert_eq!(json[0]["operation"]["path"], json!("/books/{id}"));
    assert_eq!(json[0]["chosen"], json!(false));
    assert_eq!(json[1]["kind"], json!("ambiguous"));
    assert_eq!(json[1]["key"], json!("all"));
    assert_eq!(json[1]["candidates"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        json[2],
        json!({"index": 3, "key": "#3", "kind": "notInSpec", "methods": ["GET"]})
    );
    let MatchResult::Matched {
        operation,
        chosen,
        candidates,
    } = &second[1].result
    else {
        panic!("{:?}", second[1]);
    };
    assert!(*chosen);
    assert_eq!(operation.spec_id, "spec/shelf.yaml");
    assert_eq!(candidates.len(), 2);
    let stored = lock(&f.workspace.config).operation_choices.clone();
    assert!(stored.contains_key("api.http#all"), "{stored:?}");
}

const SHELF_JSON: &str = "openapi: 3.0.3
info: {title: Shelf, version: '2'}
paths:
  /v1/books:
    get:
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {type: array, items: {type: object, required: [id]}}
";

#[test]
fn a_send_and_the_inserted_check_use_the_spec_the_request_matched() {
    let f = fixture(&[
        ("openapi.yaml", BOOKS),
        ("spec/shelf.yaml", SHELF_JSON),
        (
            "http-client.env.json",
            r#"{"local": {"host": "http://localhost:8080"}}"#,
        ),
        ("api.http", ""),
    ]);
    let path = f.root.join("api.http");
    let text = "GET {{host}}/v1/books/7\n\n###\n# @name all\nGET {{host}}/v1/books\n";
    load(&f.workspace);
    let title = |index: usize| {
        spec_check::spec_for_request(&f.workspace, &path, text, index, Some("local".to_owned()))
            .and_then(|spec| spec.title.clone())
    };
    assert_eq!(title(1).as_deref(), Some("Books"));
    assert_eq!(
        title(2).as_deref(),
        Some("Books"),
        "ambiguous: the first spec"
    );
    choose_in(
        &f.state,
        OperationChoice {
            path: path.display().to_string(),
            key: "all".to_owned(),
            operation: Some(OperationRef {
                spec_id: "spec/shelf.yaml".to_owned(),
                method: "GET".to_owned(),
                path: "/v1/books".to_owned(),
            }),
        },
    )
    .expect("chosen");
    assert_eq!(title(2).as_deref(), Some("Shelf"));

    let request = spec_check::SchemaCheckRequest {
        path: path.display().to_string(),
        text: text.to_owned(),
        index: 2,
        method: "GET".to_owned(),
        operation_path: "/v1/books".to_owned(),
        status: 200,
        spec_id: None,
    };
    let edit = spec_check::insert_in(&f.workspace, &request).expect("inserted");
    assert!(edit.text.contains("returns 200"), "{}", edit.text);
    let unknown = spec_check::SchemaCheckRequest {
        spec_id: Some("openapi.yaml".to_owned()),
        ..request
    };
    assert_eq!(
        spec_check::insert_in(&f.workspace, &unknown)
            .expect_err("not in that spec")
            .kind,
        "spec.unknown_operation"
    );
}

#[test]
fn operation_docs_carry_bundled_schemas_in_the_contract_shape() {
    let f = fixture(&[("openapi.yaml", BOOKS)]);
    load(&f.workspace);
    let operation = OperationRef {
        spec_id: "openapi.yaml".to_owned(),
        method: "get".to_owned(),
        path: "/books/{id}".to_owned(),
    };

    let docs = spec_state::docs(&lock(&f.workspace.specs), &operation, &f.root).expect("docs");
    let unknown = spec_state::docs(
        &lock(&f.workspace.specs),
        &OperationRef {
            path: "/nope".to_owned(),
            ..operation
        },
        &f.root,
    );

    let json = serde_json::to_value(docs).expect("json");
    assert!(unknown.is_none());
    assert_eq!(json["specId"], json!("openapi.yaml"));
    assert_eq!(json["specTitle"], json!("Books"));
    assert_eq!(json["location"]["file"], json!("openapi.yaml"));
    assert!(
        json["location"]["line"]
            .as_u64()
            .is_some_and(|line| line > 1)
    );
    let params = json["parameters"].as_array().expect("parameters");
    let fields = params
        .iter()
        .find(|p| p["name"] == "fields")
        .expect("fields");
    assert_eq!(fields["in"], json!("query"));
    assert_eq!(fields["enum"], json!(["short", "full"]));
    let media = &json["responses"][0]["content"][0];
    assert_eq!(media["mediaType"], json!("application/json"));
    assert_eq!(media["schemaName"], json!("Book"));
    assert_eq!(media["schema"]["$defs"]["Book"]["required"], json!(["id"]));
    assert_eq!(json["requestBody"], json!(null));
}

#[test]
fn a_remote_spec_is_cached_reloaded_from_the_cache_and_survives_a_settings_save() {
    let f = fixture(&[]);
    let url = "https://api.example.com/openapi.json";
    let bytes = serde_json::to_vec(&json!({
        "openapi": "3.1.0",
        "info": {"title": "Remote", "version": "3"},
        "paths": {"/ping": {"get": {"responses": {"204": {"description": "pong"}}}}}
    }))
    .expect("bytes");

    let refused = store_remote(&f.workspace, url, b"{}", 1);
    let summary = store_remote(&f.workspace, url, &bytes, 1_700_000_000_000).expect("stored");
    save_settings(
        &f.workspace,
        WorkspaceSettings {
            production_pattern: "prd".to_owned(),
        },
    )
    .expect("settings");
    load(&f.workspace);

    assert_eq!(refused.expect_err("not a spec").kind, "spec.not_a_spec");
    let json = serde_json::to_value(&summary).expect("json");
    assert_eq!(
        json["source"],
        json!({"kind": "remote", "url": url, "loadedAt": 1_700_000_000_000_u64})
    );
    assert_eq!(json["id"], json!(url));
    let overview = lock(&f.workspace.specs).overview(&f.root);
    assert_eq!(overview.specs.len(), 1);
    assert_eq!(overview.endpoints[0].path, "/ping");
    let reopened = settings::load::<WorkspaceConfig>(&f.workspace.config_path);
    assert_eq!(reopened.remote_specs.len(), 1);
    assert_eq!(reopened.production_pattern.as_deref(), Some("prd"));

    remove_remote(&f.workspace, url).expect("removed");
    load(&f.workspace);
    assert!(lock(&f.workspace.specs).overview(&f.root).specs.is_empty());
    assert!(!spec_state::cache_file(&f.workspace.spec_cache, url).exists());
}

#[test]
fn a_changed_spec_document_concerns_the_specs_and_other_files_do_not() {
    let f = fixture(&[
        ("openapi.yaml", BOOKS),
        ("data/books.json", "[1, 2]"),
        ("docs/new.json", r#"{"swagger": "2.0"}"#),
    ]);
    load(&f.workspace);
    let index = lock(&f.workspace.specs);

    assert!(spec_state::concerns(&index, &f.root.join("openapi.yaml")));
    assert!(spec_state::concerns(&index, &f.root.join("docs/new.json")));
    assert!(!spec_state::concerns(
        &index,
        &f.root.join("data/books.json")
    ));
}

#[cfg(unix)]
#[test]
fn a_detected_spec_that_links_outside_an_untrusted_workspace_is_not_loaded() {
    let outside = tempfile::tempdir().expect("outside");
    std::fs::write(outside.path().join("openapi.yaml"), BOOKS).expect("spec");
    let f = fixture(&[]);
    std::os::unix::fs::symlink(
        outside.path().join("openapi.yaml"),
        f.root.join("openapi.yaml"),
    )
    .expect("symlink");

    load(&f.workspace);

    let index = lock(&f.workspace.specs);
    let summary = spec_state::summary(&index.specs[0], &f.root);
    assert_eq!(summary.state, SpecState::Invalid);
    assert_eq!(summary.problems[0].code, "spec.outside_workspace");
    assert_eq!(summary.problems[0].file, "openapi.yaml");
    assert!(index.first_ready().is_none());
    drop(index);
    assert!(spec_check::loaded_spec(&f.workspace).is_none());
}

#[test]
fn spec_downloads_use_the_network_settings_with_short_timeouts_and_the_spec_cap() {
    let network = NetworkSettings {
        connect_timeout_ms: 2_000,
        max_redirects: 3,
        proxy: ProxyMode::Manual,
        proxy_url: "http://proxy.test:3128".to_owned(),
        ..NetworkSettings::default()
    };

    let options = fetch_options(&network).expect("options");

    assert!(options.proxy.is_some());
    assert_eq!(options.max_redirects, 3);
    assert_eq!(options.connection_timeout, Duration::from_secs(2));
    assert_eq!(options.read_timeout, Duration::from_secs(10));
    assert_eq!(options.max_body_bytes, 20 * 1024 * 1024);
    assert!(!options.use_cookie_jar);
    let broken = NetworkSettings {
        proxy: ProxyMode::Manual,
        proxy_url: "socks5://proxy.test:1".to_owned(),
        ..NetworkSettings::default()
    };
    assert_eq!(
        fetch_options(&broken).expect_err("broken").kind,
        "usage.invalid_proxy"
    );
}

#[test]
fn origins_come_from_absolute_urls_only() {
    assert_eq!(
        origin_of("https://Api.example.com:8443/v1/x?q=1").as_deref(),
        Some("https://Api.example.com:8443")
    );
    assert_eq!(
        origin_of("localhost:8080/books").as_deref(),
        Some("http://localhost:8080")
    );
    assert_eq!(origin_of("/books"), None);
    assert_eq!(origin_of("{{host}}/books"), None);
    assert_eq!(origin_of("ftp://x/y"), None);
    assert_eq!(
        origin_of("https://user:pw@api.example.com/x").as_deref(),
        Some("https://api.example.com")
    );
    assert_eq!(
        origin_of("user:pw@localhost:8080/a@b").as_deref(),
        Some("http://localhost:8080")
    );
}

#[test]
fn only_http_and_https_urls_can_be_added() {
    assert!(checked_url(" https://api.example.com/openapi.json ").is_ok());
    assert!(checked_url("http://localhost:8080/v3/api-docs").is_ok());
    for bad in [
        "ftp://example.com/spec.json",
        "https://",
        "https:///x",
        "api.example.com",
        "https://a b",
        "https://user:pw@api.example.com/openapi.json",
    ] {
        assert_eq!(checked_url(bad).expect_err(bad).kind, "spec.invalid_url");
    }
}

#[test]
fn coverage_counts_operations_that_requests_of_every_http_file_reach() {
    let f = fixture(&[
        ("openapi.yaml", BOOKS),
        (
            "http-client.env.json",
            r#"{"local": {"host": "https://api.example.com/v1"}}"#,
        ),
        ("api.http", "GET {{host}}/books\n"),
        ("sub/more.http", "GET {{host}}/elsewhere\n"),
    ]);
    let local = SpecCoverageQuery {
        environment: Some("local".to_owned()),
    };
    let before = coverage_in(&f.state, &local).expect("coverage");
    assert_eq!((before.covered, before.total), (0, 0));

    load(&f.workspace);
    let coverage = coverage_in(&f.state, &local).expect("coverage");

    assert_eq!((coverage.covered, coverage.total), (1, 2));
    let uncovered: Vec<_> = coverage
        .uncovered
        .iter()
        .map(|e| (e.spec_id.as_str(), e.method.as_str(), e.path.as_str()))
        .collect();
    assert_eq!(uncovered, [("openapi.yaml", "GET", "/books/{id}")]);
    assert_eq!(
        serde_json::to_value(&coverage).expect("json")["uncovered"][0]["operationId"],
        json!("getBook")
    );
}
