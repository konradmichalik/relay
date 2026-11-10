use std::fs;
use std::path::{Path, PathBuf};

use relay_core::DiagnosticKind;
use relay_core::env::{EnvError, EnvFiles, EnvSet, Visibility, load_env};
use serde_json::json;
use tempfile::TempDir;

const PUBLIC: &str = "http-client.env.json";
const PRIVATE: &str = "http-client.private.env.json";

fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(&path, content).expect("write");
    path
}

/// Discovery returns canonical paths, so the workspace lives under a canonical temp dir.
fn workspace() -> TempDir {
    let base = fs::canonicalize(std::env::temp_dir()).expect("temp dir");
    tempfile::tempdir_in(base).expect("tempdir")
}

fn load(files: &EnvFiles, name: &str) -> EnvSet {
    load_env(files, Some(name)).expect("environment loads")
}

#[test]
fn discovery_prefers_the_nearest_directory_and_stops_at_the_workspace_root() {
    let root = workspace();
    let outside_marker = root.path().parent().expect("parent").join(PUBLIC);
    assert!(!outside_marker.exists(), "test needs a clean temp parent");
    write(root.path(), PUBLIC, "{}");
    let nested = write(root.path(), "api/v1/http-client.env.json", "{}");
    write(root.path(), "api/http-client.private.env.json", "{}");
    let http_dir = root.path().join("api/v1");

    let files = EnvFiles::discover(&http_dir, root.path());

    assert_eq!(files.public.as_deref(), Some(nested.as_path()));
    assert_eq!(
        files.private.as_deref(),
        Some(root.path().join("api").join(PRIVATE).as_path())
    );
}

#[test]
fn discovery_finds_files_in_the_workspace_root_itself() {
    let root = workspace();
    let public = write(root.path(), PUBLIC, "{}");
    fs::create_dir_all(root.path().join("deep/er")).expect("mkdir");

    let files = EnvFiles::discover(&root.path().join("deep/er"), root.path());

    assert_eq!(files.public, Some(public));
    assert_eq!(files.private, None);
}

#[test]
fn discovery_outside_the_workspace_only_checks_the_file_directory() {
    let root = workspace();
    let elsewhere = workspace();
    write(root.path(), PUBLIC, "{}");

    let files = EnvFiles::discover(elsewhere.path(), root.path());

    assert_eq!(files, EnvFiles::default());
}

#[test]
fn explicit_paths_override_discovery_per_file() {
    let root = workspace();
    write(root.path(), PUBLIC, "{}");
    let found_private = write(root.path(), PRIVATE, "{}");
    let explicit = write(root.path(), "custom/env.json", "{}");

    let files = EnvFiles::locate(root.path(), root.path(), Some(explicit.clone()), None);

    assert_eq!(files.public, Some(explicit));
    assert_eq!(files.private, Some(found_private));
}

#[test]
fn private_values_override_public_ones_and_keep_their_source() {
    let root = workspace();
    let public = write(
        root.path(),
        PUBLIC,
        r#"{"dev": {"host": "h", "token": "public"}}"#,
    );
    let private = write(root.path(), PRIVATE, r#"{"dev": {"token": "secret"}}"#);
    let set = load(&EnvFiles::discover(root.path(), root.path()), "dev");

    let token = set.get("token").expect("token");
    assert_eq!(token.value, json!("secret"));
    assert_eq!(token.source.file, private);
    assert_eq!(token.source.environment, "dev");
    assert_eq!(token.source.visibility, Visibility::Private);

    let host = set.get("host").expect("host");
    assert_eq!(host.source.file, public);
    assert_eq!(host.source.visibility, Visibility::Public);
}

#[test]
fn nested_values_stay_json() {
    let root = workspace();
    write(
        root.path(),
        PUBLIC,
        r#"{"dev": {"api": {"base": "x", "ids": [1, 2]}}}"#,
    );
    let set = load(&EnvFiles::discover(root.path(), root.path()), "dev");

    assert_eq!(
        set.get("api").expect("api").value,
        json!({"base": "x", "ids": [1, 2]})
    );
}

#[test]
fn shared_is_an_ordinary_environment_in_ijhttp_2025_2() {
    let root = workspace();
    write(
        root.path(),
        PUBLIC,
        r#"{"$shared": {"a": "S"}, "dev": {"b": "P"}}"#,
    );
    let set = load(&EnvFiles::discover(root.path(), root.path()), "dev");

    assert!(set.get("a").is_none());
    assert_eq!(set.available, vec!["$shared".to_owned(), "dev".to_owned()]);
}

#[test]
fn an_environment_defined_only_in_the_private_file_is_selectable() {
    let root = workspace();
    write(root.path(), PUBLIC, r#"{"dev": {}}"#);
    write(root.path(), PRIVATE, r#"{"stage": {"k": "v"}}"#);
    let set = load(&EnvFiles::discover(root.path(), root.path()), "stage");

    assert_eq!(set.get("k").expect("k").value, json!("v"));
    assert_eq!(set.available, vec!["dev".to_owned(), "stage".to_owned()]);
}

#[test]
fn unknown_environment_lists_available_names() {
    let root = workspace();
    write(root.path(), PUBLIC, r#"{"prod": {}, "dev": {}}"#);
    write(root.path(), PRIVATE, r#"{"local": {}}"#);

    let err = load_env(&EnvFiles::discover(root.path(), root.path()), Some("stage"))
        .expect_err("unknown environment");

    assert_eq!(
        err,
        EnvError::UnknownEnvironment {
            name: "stage".to_owned(),
            available: vec!["dev".to_owned(), "local".to_owned(), "prod".to_owned()],
        }
    );
    assert_eq!(err.kind(), DiagnosticKind::UnknownEnvironment);
    assert_eq!(err.kind().code(), "usage.unknown_environment");
    assert!(err.to_string().contains("dev, local, prod"));
}

#[test]
fn selecting_an_environment_without_env_files_is_unknown() {
    let err = load_env(&EnvFiles::default(), Some("dev")).expect_err("no files");
    assert_eq!(err.kind(), DiagnosticKind::UnknownEnvironment);
}

#[test]
fn no_selected_environment_yields_no_values_but_lists_names() {
    let root = workspace();
    write(root.path(), PUBLIC, r#"{"dev": {"a": 1}}"#);
    let set = load_env(&EnvFiles::discover(root.path(), root.path()), None).expect("loads");

    assert!(set.get("a").is_none());
    assert_eq!(set.available, vec!["dev".to_owned()]);
}

#[test]
fn invalid_json_and_wrong_shapes_are_usage_errors() {
    let root = workspace();
    let broken = write(root.path(), "a/http-client.env.json", "{ nope");
    let shaped = write(root.path(), "b/http-client.env.json", r#"{"dev": 3}"#);

    for path in [broken, shaped] {
        let files = EnvFiles {
            public: Some(path.clone()),
            ..EnvFiles::default()
        };
        let err = load_env(&files, Some("dev")).expect_err("invalid file");
        assert_eq!(err.kind().code(), "usage.invalid_env_file");
        assert!(err.to_string().contains(&path.display().to_string()));
    }
}

#[test]
fn a_missing_explicit_file_is_a_usage_error() {
    let root = workspace();
    let files = EnvFiles::locate(
        root.path(),
        root.path(),
        Some(root.path().join("missing.json")),
        None,
    );
    let err = load_env(&files, Some("dev")).expect_err("missing file");
    assert_eq!(err.kind().code(), "usage.missing_env_file");
}

#[test]
fn security_auth_blocks_are_collected_with_their_source() {
    let root = workspace();
    write(
        root.path(),
        PUBLIC,
        r#"{"dev": {"Security": {"Auth": {"api": {"Type": "OAuth2", "Grant Type": "Client Credentials"}}}}}"#,
    );
    let private = write(
        root.path(),
        PRIVATE,
        r#"{"dev": {"Security": {"Auth": {"api": {"Client Secret": "s"}}}}}"#,
    );
    let set = load(&EnvFiles::discover(root.path(), root.path()), "dev");

    assert_eq!(set.auth.len(), 2);
    let public = &set.auth[0];
    assert_eq!(public.id, "api");
    assert_eq!(public.auth_type.as_deref(), Some("OAuth2"));
    assert_eq!(public.source.visibility, Visibility::Public);
    assert_eq!(set.auth[1].source.file, private);
    assert_eq!(set.auth[1].raw, json!({"Client Secret": "s"}));
}

#[test]
fn a_discovered_env_file_linking_outside_the_workspace_is_refused() {
    let parent = workspace();
    let other = write(
        parent.path(),
        "other/http-client.private.env.json",
        r#"{"dev": {"token": "foreign"}}"#,
    );
    let root = parent.path().join("project");
    fs::create_dir_all(&root).expect("mkdir");
    std::os::unix::fs::symlink(&other, root.join(PRIVATE)).expect("symlink");

    let err = load_env(&EnvFiles::discover(&root, &root), Some("dev"))
        .expect_err("file outside the workspace");

    assert_eq!(err.kind().code(), "usage.env_file_outside_workspace");
    assert!(err.to_string().contains("--private-env-file"), "{err}");
    assert!(!err.to_string().contains("foreign"));
}

#[test]
fn an_explicit_env_file_outside_the_workspace_is_allowed() {
    let parent = workspace();
    let other = write(
        parent.path(),
        "other/http-client.private.env.json",
        r#"{"dev": {"token": "foreign"}}"#,
    );
    let root = parent.path().join("project");
    fs::create_dir_all(&root).expect("mkdir");
    std::os::unix::fs::symlink(&other, root.join(PRIVATE)).expect("symlink");

    let files = EnvFiles::locate(&root, &root, None, Some(root.join(PRIVATE)));

    assert_eq!(
        load(&files, "dev").get("token").expect("token").value,
        json!("foreign")
    );
}

#[test]
fn discovery_from_a_relative_directory_reaches_the_workspace_root() {
    let root = workspace();
    let public = write(root.path(), PUBLIC, "{}");
    fs::create_dir_all(root.path().join("api")).expect("mkdir");
    // The bug only shows when the workspace root is the current directory.
    std::env::set_current_dir(root.path()).expect("chdir");

    let files = EnvFiles::discover(Path::new("api"), root.path());

    assert_eq!(files.public, Some(public));
}
