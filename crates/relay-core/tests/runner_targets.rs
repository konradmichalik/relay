//! Request URLs resolved for spec matching in the app, without sending anything.

use std::collections::BTreeMap;

use relay_core::runner::{RunOptions, request_targets};
use serde_json::json;

#[test]
fn urls_are_resolved_with_the_environment_and_globals_and_unknown_names_stay() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::write(
        root.join("http-client.env.json"),
        r#"{"local": {"host": "http://localhost:8080"}}"#,
    )
    .expect("env");
    let path = root.join("api.http");
    let text = "### List\nGET {{host}}/books?q={{q}}\n\n###\n# @name create\nPOST {{host}}/shelves/{{shelf}}/{{missing}}\n";
    let options = RunOptions {
        environment: Some("local".to_owned()),
        ..RunOptions::new(root.clone())
    };
    let globals = BTreeMap::from([("shelf".to_owned(), json!("s1"))]);

    let targets = request_targets(&options, &globals, &path, text).expect("targets");

    let seen: Vec<_> = targets
        .iter()
        .map(|t| (t.index, t.key.as_str(), t.method.as_str(), t.url.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            (1, "List", "GET", "http://localhost:8080/books?q={{q}}"),
            (
                2,
                "create",
                "POST",
                "http://localhost:8080/shelves/s1/{{missing}}"
            ),
        ]
    );
}

#[test]
fn an_unknown_environment_is_an_error_as_when_sending() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    let options = RunOptions {
        environment: Some("nope".to_owned()),
        ..RunOptions::new(root.clone())
    };

    let result = request_targets(
        &options,
        &BTreeMap::new(),
        &root.join("a.http"),
        "GET http://h/\n",
    );

    assert!(result.is_err());
}
