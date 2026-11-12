//! The app's variables screen: every name a workspace knows for one file and environment, with
//! the winning source, what it overrides, the names the file uses, and a reveal of one value.

#[path = "runner_support/mod.rs"]
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use relay_core::env::{EnvLines, ValueSource, Visibility, key_lines};
use relay_core::resolve::VariableSource;
use relay_core::runner::{OverviewEntry, RunOptions, reveal_variable, variable_overview};
use serde_json::{Value, json};
use support::write;

const TEXT: &str = "@page = 2\n\nGET http://{{host}}/x?p={{page}}&t={{token}}&q={{query}}&u={{user.id}}\n\n###\n< {% request.variables.set(\"sig\", \"x\"); client.global.set(\"later\", \"y\"); %}\nGET http://{{host}}/{{sig}}/{{$uuid}}\n";

fn workspace() -> (tempfile::TempDir, PathBuf, RunOptions) {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    write(
        &root,
        "http-client.env.json",
        "{\n  \"local\": {\n    \"host\": \"h.example\",\n    \"token\": \"public-token\"\n  }\n}\n",
    );
    write(
        &root,
        "http-client.private.env.json",
        "{\n  \"local\": {\n    \"token\": \"s3cret\"\n  }\n}\n",
    );
    let options = RunOptions {
        environment: Some("local".to_owned()),
        ..RunOptions::new(root.clone())
    };
    (temp, root, options)
}

fn globals() -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("session".to_owned(), json!("abc")),
        ("page".to_owned(), json!(9)),
    ])
}

fn entry<'a>(entries: &'a [OverviewEntry], name: &str) -> &'a OverviewEntry {
    entries
        .iter()
        .find(|e| e.explanation.name == name)
        .unwrap_or_else(|| panic!("`{name}` is listed"))
}

fn env_file(source: Option<&VariableSource>) -> Option<(PathBuf, Visibility)> {
    match source {
        Some(VariableSource::Env(value)) => Some((value.file.clone(), value.visibility)),
        _ => None,
    }
}

#[test]
fn the_overview_lists_every_source_and_the_names_the_file_uses() {
    let (_temp, root, options) = workspace();
    let path = root.join("api.http");

    let entries = variable_overview(&options, &globals(), &path, TEXT).expect("context");

    let names: Vec<&str> = entries
        .iter()
        .map(|e| e.explanation.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "host", "later", "page", "query", "session", "sig", "token", "user"
        ]
    );
    let host = entry(&entries, "host");
    assert!(host.used);
    assert_eq!(host.explanation.value.as_deref(), Some("h.example"));
    assert_eq!(
        env_file(host.explanation.source.as_ref()),
        Some((root.join("http-client.env.json"), Visibility::Public))
    );
    let page = entry(&entries, "page");
    assert_eq!(page.explanation.value.as_deref(), Some("2"));
    assert!(matches!(
        page.explanation.source,
        Some(VariableSource::InPlace { .. })
    ));
    assert_eq!(page.explanation.overrides, [VariableSource::Global]);
    let token = entry(&entries, "token");
    assert_eq!(token.explanation.value.as_deref(), Some("***"));
    assert!(token.explanation.masked);
    assert_eq!(
        env_file(token.explanation.overrides.first()),
        Some((root.join("http-client.env.json"), Visibility::Public))
    );
    for missing in ["query", "user"] {
        let missing = entry(&entries, missing);
        assert!(missing.used);
        assert_eq!(missing.explanation.source, None);
    }
    let sig = entry(&entries, "sig");
    assert_eq!(sig.explanation.source, Some(VariableSource::Request));
    assert_eq!(sig.explanation.value, None);
    let later = entry(&entries, "later");
    assert_eq!(later.explanation.source, Some(VariableSource::Request));
    assert!(!later.used);
    let session = entry(&entries, "session");
    assert_eq!(session.explanation.source, Some(VariableSource::Global));
    assert_eq!(session.explanation.value.as_deref(), Some("abc"));
    assert!(!session.used);
}

#[test]
fn a_reveal_returns_the_one_value_asked_for() {
    let (_temp, root, options) = workspace();
    let path = root.join("api.http");
    let reveal = |name: &str| {
        reveal_variable(&options, &BTreeMap::default(), &path, TEXT, name).expect("context")
    };

    assert_eq!(reveal("token").as_deref(), Some("s3cret"));
    assert_eq!(reveal("host").as_deref(), Some("h.example"));
    assert_eq!(reveal("query"), None);
    assert_eq!(reveal("$uuid"), None);
}

#[test]
fn without_an_environment_only_the_file_and_the_session_are_listed() {
    let (_temp, root, options) = workspace();
    let options = RunOptions {
        environment: None,
        ..options
    };

    let entries =
        variable_overview(&options, &globals(), &root.join("api.http"), "").expect("context");

    let names: Vec<&str> = entries
        .iter()
        .map(|e| e.explanation.name.as_str())
        .collect();
    assert_eq!(names, ["page", "session"]);
}

#[test]
fn env_keys_have_their_line_in_the_selected_environment_only() {
    let text = "{\n  \"$shared\": {\"host\": 1},\n  \"local\": {\n    \"host\": \"a\",\n    \"nested\": {\"host\": 2, \"x\": [1, {\"token\": 3}]},\n    \"q\\\"uote\": \"{\",\n    \"token\": \"b\"\n  },\n  \"staging\": {\"host\": \"c\"}\n}\n";

    let lines = key_lines(text, "local");

    assert_eq!(
        lines,
        BTreeMap::from([
            ("host".to_owned(), 4),
            ("nested".to_owned(), 5),
            ("q\"uote".to_owned(), 6),
            ("token".to_owned(), 7),
        ])
    );
    assert_eq!(
        key_lines(text, "staging"),
        BTreeMap::from([("host".to_owned(), 9)])
    );
    assert!(key_lines("not json", "local").is_empty());
}

#[test]
fn env_lines_are_read_once_per_file_and_environment() {
    let (_temp, root, options) = workspace();
    let entries =
        variable_overview(&options, &globals(), &root.join("api.http"), TEXT).expect("context");
    let token = entry(&entries, "token");
    let mut lines = EnvLines::default();
    let line = |lines: &mut EnvLines, source: Option<&VariableSource>| match source {
        Some(VariableSource::Env(value)) => lines.line(value, "token"),
        _ => None,
    };

    assert_eq!(line(&mut lines, token.explanation.source.as_ref()), Some(3));
    assert_eq!(
        line(&mut lines, token.explanation.overrides.first()),
        Some(4)
    );
    let gone = ValueSource {
        file: Path::new("/nope/http-client.env.json").to_path_buf(),
        environment: "local".to_owned(),
        visibility: Visibility::Public,
    };
    assert_eq!(lines.line(&gone, "token"), None);
}
