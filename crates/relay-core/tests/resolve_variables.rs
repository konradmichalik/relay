#[path = "resolve_support/mod.rs"]
mod support;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use relay_core::env::{EnvVariable, ValueSource, Visibility};
use relay_core::resolve::{AllowEnv, ResolveContext, VariableSource, resolve};
use relay_core::{DiagnosticKind, RequestOptions, Severity};
use serde_json::{Value, json};
use support::{Workspace, body_text, error_codes, ok, url};

fn env_var(value: Value, visibility: Visibility) -> EnvVariable {
    EnvVariable {
        value,
        source: ValueSource {
            file: PathBuf::from("http-client.env.json"),
            environment: "dev".to_owned(),
            visibility,
        },
    }
}

fn set_public(ctx: &mut ResolveContext, name: &str, value: Value) {
    let var = env_var(value, Visibility::Public);
    ctx.env.public.insert(name.to_owned(), var);
}

fn set_private(ctx: &mut ResolveContext, name: &str, value: Value) {
    let var = env_var(value, Visibility::Private);
    ctx.env.private.insert(name.to_owned(), var);
}

#[test]
fn substitutes_url_headers_and_inline_body() {
    let ws = Workspace::new();
    let parsed = ws.parse(
        "POST http://{{host}}/items/{{ id }}\nX-Token: Bearer {{host}}\n\n{\"id\": \"{{id}}\"}\n",
    );
    let mut ctx = ws.ctx();
    set_public(&mut ctx, "host", json!("localhost:8080"));
    set_public(&mut ctx, "id", json!(7));

    let resolved = ok(&parsed, &ctx);

    assert_eq!(resolved.request.method, "POST");
    assert_eq!(resolved.request.url, "http://localhost:8080/items/7");
    assert_eq!(
        resolved.request.headers,
        vec![("X-Token".to_owned(), "Bearer localhost:8080".to_owned())]
    );
    assert_eq!(body_text(&resolved), "{\"id\": \"7\"}");
}

#[test]
fn json_path_names_address_nested_values() {
    let ws = Workspace::new();
    let parsed = ws.parse(
        "GET http://h/?a={{api.v.x}}&b={{api['k.y']}}&c={{api[\"k.y\"]}}&d={{api.list[1].z}}&e={{$.api.v.x}}\n",
    );
    let mut ctx = ws.ctx();
    set_public(
        &mut ctx,
        "api",
        json!({"v": {"x": "deep"}, "k.y": "dot", "list": [0, {"z": "z1"}]}),
    );

    assert_eq!(
        url(&parsed, &ctx),
        "http://h/?a=deep&b=dot&c=dot&d=z1&e=deep"
    );
}

#[test]
fn scalars_render_like_ijhttp() {
    let ws = Workspace::new();
    let parsed = ws.parse("POST http://h/\n\n{{n}} {{t}} {{z}} {{i}}\n");
    let mut ctx = ws.ctx();
    set_public(&mut ctx, "n", json!(1.50));
    set_public(&mut ctx, "t", json!(true));
    set_public(&mut ctx, "z", Value::Null);
    set_public(&mut ctx, "i", json!(10));

    assert_eq!(body_text(&ok(&parsed, &ctx)), "1.5 true null 10");
}

#[test]
fn objects_render_as_jackson_pretty_json() {
    let ws = Workspace::new();
    let parsed = ws.parse("POST http://h/\n\n{{o}}|{{e}}\n");
    let mut ctx = ws.ctx();
    set_public(
        &mut ctx,
        "o",
        json!({"a": [1, "x", {"b": null}], "e": [], "s": "q\"z"}),
    );
    set_public(&mut ctx, "e", json!({}));

    assert_eq!(
        body_text(&ok(&parsed, &ctx)),
        "{\n  \"a\" : [ 1, \"x\", {\n    \"b\" : null\n  } ],\n  \"e\" : [ ],\n  \"s\" : \"q\\\"z\"\n}|{ }"
    );
}

#[test]
fn a_top_level_array_is_a_collection_and_not_supported_yet() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{ids}}\n");
    let mut ctx = ws.ctx();
    set_public(&mut ctx, "ids", json!([1, 2]));

    assert_eq!(
        error_codes(&parsed, &ctx),
        vec!["resolve.collection_not_supported"]
    );
}

/// Pairs probed with `ijhttp` 2025.2: the left source beats the right one.
#[test]
fn precedence_matches_ijhttp() {
    let ws = Workspace::new();
    let parsed =
        ws.parse("@a = inplace\n\nGET http://h/?a={{a}}&b={{b}}&c={{c}}&d={{d}}&e={{e}}&f={{f}}\n");
    let mut ctx = ws.ctx();
    for name in ["a", "b", "c", "d", "e", "f"] {
        set_public(&mut ctx, name, json!("public"));
    }
    for name in ["a", "b", "c", "d", "e"] {
        ctx.cli_variables.insert(name.to_owned(), "cli".to_owned());
    }
    for name in ["a", "b", "c", "d"] {
        set_private(&mut ctx, name, json!("private"));
    }
    for name in ["a", "b", "c"] {
        ctx.cli_private_variables
            .insert(name.to_owned(), "cliprivate".to_owned());
    }
    for name in ["a", "b"] {
        ctx.globals.insert(name.to_owned(), json!("global"));
    }

    assert_eq!(
        url(&parsed, &ctx),
        "http://h/?a=inplace&b=global&c=cliprivate&d=private&e=cli&f=public"
    );
}

#[test]
fn a_private_value_replaces_the_public_one_without_merging() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/?s={{api.sec}}&b={{api.base}}\n");
    let mut ctx = ws.ctx();
    set_public(&mut ctx, "api", json!({"base": "B", "sec": "pub"}));
    set_private(&mut ctx, "api", json!({"sec": "priv"}));

    assert_eq!(error_codes(&parsed, &ctx), vec!["resolve.missing_variable"]);
}

#[test]
fn in_place_variables_are_file_wide_and_see_env_but_not_globals() {
    let ws = Workspace::new();
    let parsed = ws.parse(concat!(
        "@x = {{y}}-{{host}}\n",
        "@g = {{glob}}\n",
        "\n",
        "GET http://h/?x={{x}}&g={{g}}&late={{late}}\n",
        "\n",
        "###\n",
        "@y = Y\n",
        "@late = L\n",
        "GET http://h/second\n",
    ));
    let mut ctx = ws.ctx();
    set_public(&mut ctx, "host", json!("H"));
    ctx.globals.insert("glob".to_owned(), json!("G"));

    let resolved = resolve(&parsed, &parsed.requests[0], &ctx).expect("resolves");

    assert_eq!(resolved.request.url, "http://h/?x=Y-H&g&late=L");
    let warning = resolved.warnings.first().expect("warning for {{glob}}");
    assert_eq!(warning.kind, DiagnosticKind::MissingVariable);
    assert_eq!(warning.severity, Severity::Warning);
    assert!(warning.message.contains("glob"));
}

#[test]
fn duplicate_and_cyclic_in_place_variables_are_missing() {
    let ws = Workspace::new();
    let parsed = ws.parse(concat!(
        "@dup = one\n",
        "@dup = two\n",
        "@c1 = {{c2}}\n",
        "@c2 = {{c1}}\n",
        "\n",
        "GET http://h/?d={{dup}}&c={{c1}}\n",
    ));
    let request = parsed.requests.last().expect("request");
    let diagnostics = resolve(&parsed, request, &ws.ctx()).expect_err("missing");

    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(diagnostics.len(), 2, "{messages:?}");
    assert!(messages[0].contains("more than once"), "{messages:?}");
    assert!(messages[1].contains("refers to itself"), "{messages:?}");
}

#[test]
fn missing_variable_points_at_the_reference() {
    let ws = Workspace::new();
    let text = "GET http://h/{{nope}}\n";
    let parsed = ws.parse(text);
    let request = parsed.requests.last().expect("request");

    let diagnostics = resolve(&parsed, request, &ws.ctx()).expect_err("missing");

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].kind.code(), "resolve.missing_variable");
    assert_eq!(&text[diagnostics[0].span.range()], "{{nope}}");
}

#[test]
fn all_missing_variables_are_reported() {
    let ws = Workspace::new();
    let parsed = ws.parse("POST http://h/{{a}}\nX: {{b}}\n\n{{c}}\n");

    assert_eq!(error_codes(&parsed, &ws.ctx()).len(), 3);
}

#[test]
fn dynamic_variables_produce_fresh_values() {
    let ws = Workspace::new();
    let parsed = ws.parse(
        "POST http://h/\n\n{{$uuid}}|{{$random.uuid}}|{{$timestamp}}|{{$isoTimestamp}}|{{$randomInt}}\n",
    );
    let body = body_text(&ok(&parsed, &ws.ctx()));
    let parts: Vec<&str> = body.split('|').collect();

    for id in &parts[..2] {
        assert_eq!(id.len(), 36);
        assert_eq!(id.as_bytes()[14], b'4', "version 4 uuid: {id}");
    }
    assert_ne!(parts[0], parts[1]);
    let seconds: u64 = parts[2].parse().expect("timestamp");
    assert!(seconds > 1_700_000_000);
    let iso = parts[3];
    assert_eq!(iso.len(), 27, "{iso}");
    assert!(iso.ends_with('Z') && iso.as_bytes()[10] == b'T', "{iso}");
    let int: u32 = parts[4].parse().expect("random int");
    assert!(int < 1000);
}

#[test]
fn other_dynamic_variables_are_unsupported() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{$random.email}}/{{$projectRoot}}\n");

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec![
            "resolve.unsupported_variable",
            "resolve.unsupported_variable"
        ]
    );
}

#[test]
fn env_variables_need_trust() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{$env.CARGO_PKG_NAME}}\n");
    let request = parsed.requests.last().expect("request");
    let mut ctx = ws.ctx();

    let denied = resolve(&parsed, request, &ctx).expect_err("not trusted");
    assert_eq!(denied[0].kind.code(), "resolve.env_not_allowed");
    assert!(denied[0].message.contains("CARGO_PKG_NAME"));

    ctx.trust.allow_env = AllowEnv::Names(["OTHER".to_owned()].into());
    assert_eq!(error_codes(&parsed, &ctx), vec!["resolve.env_not_allowed"]);

    ctx.trust.allow_env = AllowEnv::Names(["CARGO_PKG_NAME".to_owned()].into());
    assert_eq!(url(&parsed, &ctx), "http://h/relay-core");

    ctx.trust.allow_env = AllowEnv::All;
    let resolved = ok(&parsed, &ctx);
    assert_eq!(resolved.variables[0].source, VariableSource::OsEnv);
    assert!(resolved.variables[0].source.is_secret());
}

#[test]
fn env_variables_inside_in_place_values_need_trust_too() {
    let ws = Workspace::new();
    let parsed = ws.parse("@p = {{$env.CARGO_PKG_NAME}}\n\nGET http://h/{{p}}\n");

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec!["resolve.env_not_allowed"]
    );
}

#[test]
fn provenance_records_every_reference() {
    let ws = Workspace::new();
    let text = "@i = I\n\nGET http://h/{{i}}/{{g}}/{{p}}/{{c}}/{{$uuid}}\n";
    let parsed = ws.parse(text);
    let mut ctx = ws.ctx();
    ctx.globals.insert("g".to_owned(), json!("G"));
    set_private(&mut ctx, "p", json!("secret"));
    ctx.cli_variables.insert("c".to_owned(), "C".to_owned());

    let resolved = ok(&parsed, &ctx);
    let names: Vec<&str> = resolved.variables.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["i", "g", "p", "c", "$uuid"]);
    let vars = &resolved.variables;
    assert!(
        matches!(vars[0].source, VariableSource::InPlace { span } if &text[span.range()] == "@i = I")
    );
    assert_eq!(vars[1].source, VariableSource::Global);
    assert!(
        matches!(&vars[2].source, VariableSource::Env(s) if s.visibility == Visibility::Private)
    );
    assert!(vars[2].source.is_secret());
    assert_eq!(vars[2].value, "secret");
    assert_eq!(vars[3].source, VariableSource::Cli);
    assert_eq!(vars[4].source, VariableSource::Dynamic);
    assert_eq!(&text[vars[1].span.range()], "{{g}}");
}

#[test]
fn directives_map_to_request_options() {
    let ws = Workspace::new();
    let parsed = ws.parse(concat!(
        "# @no-redirect\n",
        "# @no-cookie-jar\n",
        "# @timeout 5\n",
        "# @connection-timeout 250ms\n",
        "GET http://h/\n",
    ));
    let options = ok(&parsed, &ws.ctx()).request.options;

    assert!(!options.follow_redirects);
    assert_eq!(options.read_timeout.as_secs(), 5);
    assert_eq!(options.connection_timeout.as_millis(), 250);
}

#[test]
fn run_defaults_apply_and_directives_win() {
    let ws = Workspace::new();
    let parsed = ws.parse("# @timeout 5\nGET http://h/\n");
    let mut ctx = ws.ctx();
    ctx.request_defaults = RequestOptions {
        connection_timeout: Duration::from_secs(2),
        read_timeout: Duration::from_secs(3),
        max_redirects: 4,
        ..RequestOptions::default()
    };

    let options = ok(&parsed, &ctx).request.options;

    assert_eq!(options.read_timeout, Duration::from_secs(5));
    assert_eq!(options.connection_timeout, Duration::from_secs(2));
    assert_eq!(options.max_redirects, 4);
}

#[test]
fn invalid_and_unsupported_requests_are_not_resolved() {
    let ws = Workspace::new();
    let unsupported = ws.parse("WEBSOCKET ws://h/socket\n");
    assert_eq!(
        error_codes(&unsupported, &ws.ctx()),
        vec!["resolve.request_unsupported"]
    );

    let path = ws.write("broken.http", b"GET http://h/\nnot a header\n");
    let text = std::fs::read_to_string(&path).expect("read");
    let invalid = relay_core::parse_file(&path, &text);
    assert_eq!(
        error_codes(&invalid, &ws.ctx()),
        vec!["resolve.request_invalid"]
    );
}

#[test]
fn a_duplicate_name_inside_an_in_place_value_is_an_error() {
    let ws = Workspace::new();
    let parsed = ws.parse(concat!(
        "@host = a\n",
        "@host = b\n",
        "@url = {{host}}/x\n",
        "\n",
        "GET http://{{url}}\n",
    ));
    let request = parsed.requests.last().expect("request");

    let diagnostics = resolve(&parsed, request, &ws.ctx()).expect_err("duplicate");

    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].kind.code(), "resolve.missing_variable");
    assert!(diagnostics[0].message.contains("more than once"));
}

/// `@v0 = {{v1}}` … `@v{len} = end`, requested through `{{v0}}`.
fn chain(len: usize) -> String {
    let mut text = String::new();
    for n in 0..len {
        let _ = writeln!(text, "@v{n} = {{{{v{}}}}}", n + 1);
    }
    let _ = write!(text, "@v{len} = end\n\nGET http://h/{{{{v0}}}}\n");
    text
}

#[test]
fn long_in_place_chains_are_cut_off() {
    let ws = Workspace::new();
    let text = chain(200);
    let parsed = ws.parse(&text);

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec!["resolve.nesting_too_deep"]
    );
}

#[test]
fn moderate_in_place_chains_resolve() {
    let ws = Workspace::new();
    let text = chain(20);

    assert_eq!(url(&ws.parse(&text), &ws.ctx()), "http://h/end");
}
