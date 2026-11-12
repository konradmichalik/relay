//! Variable explanations for the editor's hover and ⌘I (concept §6.3): value, winning source and
//! the sources it overrides, with the resolver's precedence and masking.

#[path = "resolve_support/mod.rs"]
mod support;

use std::path::PathBuf;

use relay_core::ParsedFile;
use relay_core::env::{EnvVariable, ValueSource, Visibility};
use relay_core::resolve::{AllowEnv, Explanation, ResolveContext, VariableSource, explain};
use serde_json::{Value, json};
use support::Workspace;

fn env_var(value: Value, visibility: Visibility) -> EnvVariable {
    EnvVariable {
        value,
        source: ValueSource {
            file: PathBuf::from(match visibility {
                Visibility::Public => "http-client.env.json",
                Visibility::Private => "http-client.private.env.json",
            }),
            environment: "dev".to_owned(),
            visibility,
        },
    }
}

fn set(ctx: &mut ResolveContext, name: &str, value: Value, visibility: Visibility) {
    let layer = match visibility {
        Visibility::Public => &mut ctx.env.public,
        Visibility::Private => &mut ctx.env.private,
    };
    layer.insert(name.to_owned(), env_var(value, visibility));
}

/// Explains the reference whose text starts with `needle` (offset just inside the braces).
fn at(parsed: &ParsedFile, ctx: &ResolveContext, needle: &str) -> Explanation {
    let offset = parsed.source.find(needle).expect("needle") + 2;
    explain(parsed, ctx, offset).expect("a variable at the offset")
}

fn kinds(sources: &[VariableSource]) -> Vec<&'static str> {
    sources
        .iter()
        .map(|source| match source {
            VariableSource::InPlace { .. } => "inPlace",
            VariableSource::Global => "global",
            VariableSource::Cli => "cli",
            VariableSource::CliPrivate => "cliPrivate",
            VariableSource::Once => "once",
            VariableSource::Env(s) if s.visibility == Visibility::Private => "private",
            VariableSource::Env(_) => "public",
            VariableSource::Dynamic => "dynamic",
            VariableSource::OsEnv => "osEnv",
            VariableSource::Auth { .. } => "auth",
            VariableSource::Request => "request",
        })
        .collect()
}

#[test]
fn the_winner_lists_every_lower_source_it_overrides() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://{{host}}/x\n");
    let mut ctx = ws.ctx();
    set(
        &mut ctx,
        "host",
        json!("public.example"),
        Visibility::Public,
    );
    set(
        &mut ctx,
        "host",
        json!("private.example"),
        Visibility::Private,
    );
    ctx.globals
        .insert("host".to_owned(), json!("global.example"));

    let info = at(&parsed, &ctx, "{{host}}");

    assert_eq!(info.name, "host");
    assert_eq!(info.value.as_deref(), Some("global.example"));
    assert!(!info.masked);
    assert_eq!(kinds(&[info.source.expect("source")]), ["global"]);
    assert_eq!(kinds(&info.overrides), ["private", "public"]);
    assert!(!info.blocked_by_trust);
}

#[test]
fn an_in_place_variable_wins_and_carries_its_definition() {
    let ws = Workspace::new();
    let parsed = ws.parse("@id = 7\n\nGET http://h/{{id}}\n");
    let mut ctx = ws.ctx();
    set(&mut ctx, "id", json!(1), Visibility::Public);

    let info = at(&parsed, &ctx, "{{id}}");

    assert_eq!(info.value.as_deref(), Some("7"));
    let Some(VariableSource::InPlace { span }) = info.source else {
        panic!("in-place source expected, got {:?}", info.source);
    };
    assert_eq!(span.start.line, 1);
    assert_eq!(kinds(&info.overrides), ["public"]);
}

#[test]
fn private_values_are_masked() {
    let ws = Workspace::new();
    let parsed = ws.parse("@auth = Bearer {{token}}\n\nGET http://h/{{token}}?a={{auth}}\n");
    let mut ctx = ws.ctx();
    set(
        &mut ctx,
        "token",
        json!("s3cret-token"),
        Visibility::Private,
    );

    let direct = at(&parsed, &ctx, "{{token}}?");
    let through_in_place = at(&parsed, &ctx, "{{auth}}");

    assert_eq!(direct.value.as_deref(), Some("***"));
    assert!(direct.masked);
    assert_eq!(through_in_place.value.as_deref(), Some("Bearer ***"));
    assert!(through_in_place.masked);
}

#[test]
fn a_global_equal_to_a_private_value_is_masked() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{copy}}?b={{other}}\n");
    let mut ctx = ws.ctx();
    set(&mut ctx, "token", json!("abc"), Visibility::Private);
    ctx.globals.insert("copy".to_owned(), json!("abc"));
    ctx.globals.insert("other".to_owned(), json!("plain"));

    assert_eq!(at(&parsed, &ctx, "{{copy}}").value.as_deref(), Some("***"));
    assert_eq!(
        at(&parsed, &ctx, "{{other}}").value.as_deref(),
        Some("plain")
    );
}

#[test]
fn a_missing_variable_has_no_value_and_no_source() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{nope}}\n");

    let info = at(&parsed, &ws.ctx(), "{{nope}}");

    assert_eq!(info.value, None);
    assert_eq!(info.source, None);
    assert!(info.overrides.is_empty());
}

#[test]
fn dynamic_variables_are_not_known_before_sending() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{$uuid}}\n");

    let info = at(&parsed, &ws.ctx(), "{{$uuid}}");

    assert_eq!(info.value, None);
    assert_eq!(info.source, Some(VariableSource::Dynamic));
}

#[test]
fn process_env_is_blocked_until_trusted() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{$env.HOME}}\n");
    let mut ctx = ws.ctx();

    let blocked = at(&parsed, &ctx, "{{$env.HOME}}");
    ctx.trust.allow_env = AllowEnv::All;
    let allowed = at(&parsed, &ctx, "{{$env.HOME}}");

    assert!(blocked.blocked_by_trust);
    assert_eq!(blocked.value, None);
    assert_eq!(blocked.source, Some(VariableSource::OsEnv));
    assert!(!allowed.blocked_by_trust);
    assert_eq!(allowed.value.as_deref(), Some("***"));
    assert!(allowed.masked);
}

#[test]
fn offsets_outside_a_reference_explain_nothing() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/{{id}}/x\nX-A: {{id}}\n");
    let ctx = ws.ctx();
    let start = parsed.source.find("{{id}}").expect("ref");

    assert!(explain(&parsed, &ctx, start - 1).is_none());
    assert!(explain(&parsed, &ctx, start).is_some());
    assert!(explain(&parsed, &ctx, start + "{{id}}".len()).is_some());
    assert!(explain(&parsed, &ctx, start + "{{id}}/".len()).is_none());
    let header = parsed.source.rfind("{{id}}").expect("header ref") + 3;
    assert_eq!(
        explain(&parsed, &ctx, header).map(|info| info.name),
        Some("id".to_owned())
    );
}
