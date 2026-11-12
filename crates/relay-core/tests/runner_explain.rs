//! The app's variable explanation: unsaved text, env files found like a run finds them, and the
//! globals of the window's session.

#[path = "runner_support/mod.rs"]
mod support;

use std::collections::BTreeMap;

use relay_core::engine::HttpEngine;
use relay_core::env::Visibility;
use relay_core::resolve::VariableSource;
use relay_core::runner::{
    RunOptions, RunSession, Runner, Selector, explain_variable, list_variables,
};
use serde_json::json;
use support::{options, start_echo, write};

#[test]
fn env_files_are_found_for_unsaved_text() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    write(
        &root,
        "http-client.env.json",
        r#"{"local": {"host": "public.example"}}"#,
    );
    write(
        &root,
        "http-client.private.env.json",
        r#"{"local": {"host": "private.example"}}"#,
    );
    let path = root.join("api.http");
    let text = "GET http://{{host}}/x\n";
    let options = RunOptions {
        environment: Some("local".to_owned()),
        ..RunOptions::new(root.clone())
    };

    let info = explain_variable(&options, &BTreeMap::default(), &path, text, 13)
        .expect("context")
        .expect("variable");

    assert_eq!(info.value.as_deref(), Some("***"));
    let Some(VariableSource::Env(source)) = info.source else {
        panic!("env source expected, got {:?}", info.source);
    };
    assert_eq!(source.visibility, Visibility::Private);
    assert_eq!(source.environment, "local");
    assert_eq!(source.file, root.join("http-client.private.env.json"));
    assert!(
        matches!(&info.overrides[..], [VariableSource::Env(public)] if public.visibility == Visibility::Public)
    );
}

#[test]
fn an_unknown_environment_is_a_usage_error() {
    let temp = tempfile::tempdir().expect("tempdir");
    write(temp.path(), "http-client.env.json", r#"{"local": {}}"#);
    let options = RunOptions {
        environment: Some("nope".to_owned()),
        ..RunOptions::new(temp.path().to_path_buf())
    };

    let error = explain_variable(
        &options,
        &BTreeMap::default(),
        &temp.path().join("a.http"),
        "GET http://{{x}}\n",
        13,
    )
    .expect_err("unknown environment");

    assert!(error.kind().starts_with("usage."), "{error}");
}

#[tokio::test]
async fn globals_of_the_session_are_readable_and_explained() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let text = "GET {{host}}/login\n\n> {% client.global.set(\"token\", \"t-1\"); %}\n\n###\nGET {{host}}/me?t={{token}}\n";
    let path = write(temp.path(), "api.http", text);
    let options = options(temp.path(), &host);
    let runner = Runner::new(HttpEngine::new().expect("engine"), options.clone());
    let mut session = RunSession::default();
    let plan = runner
        .plan_request_text(&path, text, &Selector::Key("1".to_owned()))
        .expect("plan");
    runner.execute_in(plan, &mut session, &mut |_| {}).await;

    let offset = text.find("{{token}}").expect("ref") + 2;
    let info = explain_variable(&options, session.globals(), &path, text, offset)
        .expect("context")
        .expect("variable");

    assert_eq!(session.globals().get("token"), Some(&json!("t-1")));
    assert_eq!(info.value.as_deref(), Some("t-1"));
    assert_eq!(info.source, Some(VariableSource::Global));
    session.clear_globals();
    assert!(session.globals().is_empty());
}

#[test]
fn the_selected_environment_is_listed_by_name_with_private_values_masked() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    write(
        &root,
        "http-client.env.json",
        r#"{"local": {"host": "public.example", "page": 2}, "staging": {"other": "x"}}"#,
    );
    write(
        &root,
        "http-client.private.env.json",
        r#"{"local": {"host": "private.example", "password": "s3cret"}}"#,
    );
    let options = RunOptions {
        environment: Some("local".to_owned()),
        ..RunOptions::new(root.clone())
    };

    let listed =
        list_variables(&options, &BTreeMap::default(), &root.join("api.http")).expect("context");

    let shown: Vec<_> = listed
        .iter()
        .map(|info| (info.name.as_str(), info.value.as_deref(), info.masked))
        .collect();
    assert_eq!(
        shown,
        [
            ("host", Some("***"), true),
            ("page", Some("2"), false),
            ("password", Some("***"), true),
        ]
    );
    assert_eq!(listed[0].overrides.len(), 1);
}

#[test]
fn without_an_environment_nothing_is_listed() {
    let temp = tempfile::tempdir().expect("tempdir");
    write(
        temp.path(),
        "http-client.env.json",
        r#"{"local": {"host": "h"}}"#,
    );
    let options = RunOptions::new(temp.path().to_path_buf());

    let listed = list_variables(&options, &BTreeMap::default(), &temp.path().join("a.http"))
        .expect("context");

    assert!(listed.is_empty());
}

#[test]
fn names_a_pre_request_handler_sets_are_explained_without_running_it() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    write(
        &root,
        "http-client.env.json",
        r#"{"local": {"token": "from-env"}}"#,
    );
    write(&root, "sign.js", "client.global.set('fromFile', 1);\n");
    let path = root.join("api.http");
    let text = "@id = 7\n\n< {%\n  request.variables.set(\"sig\", \"x\");\n  client.global.set('token', 'y');\n  client.global.set('id', 'z');\n%}\n< sign.js\nGET http://h/{{sig}}?t={{token}}&id={{id}}&f={{fromFile}}\n\n###\nGET http://h/{{sig}}\n";
    let options = RunOptions {
        environment: Some("local".to_owned()),
        ..RunOptions::new(root.clone())
    };
    let explain = |needle: &str, nth: usize| {
        let offset = text.match_indices(needle).nth(nth).expect("needle").0 + 2;
        explain_variable(&options, &BTreeMap::default(), &path, text, offset)
            .expect("context")
            .expect("variable")
    };

    let sig = explain("{{sig}}", 0);
    assert_eq!(sig.source, Some(VariableSource::Request));
    assert_eq!(sig.value, None);
    assert!(sig.overrides.is_empty());

    let token = explain("{{token}}", 0);
    assert_eq!(token.source, Some(VariableSource::Request));
    assert_eq!(token.value, None);
    assert!(
        matches!(&token.overrides[..], [VariableSource::Env(public)] if public.visibility == Visibility::Public),
        "{:?}",
        token.overrides
    );

    let id = explain("{{id}}", 0);
    assert!(matches!(id.source, Some(VariableSource::InPlace { .. })));
    assert_eq!(id.value.as_deref(), Some("7"));
    assert_eq!(id.overrides, [VariableSource::Request]);

    let from_file = explain("{{fromFile}}", 0);
    assert_eq!(from_file.source, Some(VariableSource::Request));

    let other_block = explain("{{sig}}", 1);
    assert_eq!(other_block.source, None);
}
