//! What trusting a workspace would unlock (M2-15): the `$env.*` names its files read and the
//! referenced files that resolve outside a file's trust root.

#[path = "runner_support/mod.rs"]
mod support;

use relay_core::runner::trust_needs;
use support::write;

#[test]
fn lists_env_names_and_outside_references_sorted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let base = temp.path().canonicalize().expect("base");
    let root = base.join("project");
    std::fs::create_dir_all(root.join(".git")).expect("git");
    write(&base, "shared/body.json", "{}");
    write(&base, "shared/check.js", "");
    write(&base, "shared/sign.js", "");
    write(&root, "inside.json", "{}");
    let api = write(
        &root,
        "api.http",
        "@t = {{$env.TOKEN}}\n\n< ../shared/sign.js\nPOST http://h/{{$env.BASE}}\nX-A: {{$env.TOKEN}}\n\n< ../shared/body.json\n\n> ../shared/check.js\n\n>> ../out/result.json\n\n###\nPOST http://h/\n\n< ./inside.json\n\n>> {{$projectRoot}}/out.json\n",
    );
    let other = write(&root, "sub/other.http", "GET http://h/{{$env.API_KEY}}\n");

    let needs = trust_needs(&[api, other]);

    assert_eq!(needs.env_names, ["API_KEY", "BASE", "TOKEN"]);
    assert_eq!(
        needs.outside_paths,
        [
            "../out/result.json",
            "../shared/body.json",
            "../shared/check.js",
            "../shared/sign.js"
        ]
    );
}

#[test]
fn a_workspace_without_needs_reports_nothing() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = write(temp.path(), "a.http", "GET http://h/{{host}}\n");

    let needs = trust_needs(&[file, temp.path().join("missing.http")]);

    assert!(needs.env_names.is_empty());
    assert!(needs.outside_paths.is_empty());
}
