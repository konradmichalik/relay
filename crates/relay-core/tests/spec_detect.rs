//! Finding spec files in a workspace (concept §7.2).

use std::fs;
use std::path::{Path, PathBuf};

use relay_core::spec::{SpecFormat, SpecKind, detect};

const OPENAPI: &str = "openapi: 3.1.0\ninfo: {title: t, version: '1'}\npaths: {}\n";

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn relatives(root: &Path) -> Vec<PathBuf> {
    detect(root).into_iter().map(|f| f.relative).collect()
}

#[test]
fn finds_specs_by_name_and_by_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "openapi.yaml", OPENAPI);
    write(
        root,
        "service/swagger.json",
        r#"{"swagger": "2.0", "paths": {}}"#,
    );
    write(root, "service/books.openapi.yml", OPENAPI);
    write(root, "docs/v1/api.yaml", OPENAPI);
    write(root, "docs/readme.yaml", "title: not a spec\n");
    write(root, "api/schema.json", r#"{"info": {"openapi": "3.0.0"}}"#);
    write(
        root,
        "spec/catalog.json",
        r#"{"openapi": "3.0.3", "paths": {}}"#,
    );
    write(root, "config/services.yaml", OPENAPI);
    write(root, "openapi.txt", OPENAPI);
    write(root, "node_modules/pkg/openapi.yaml", OPENAPI);
    write(root, "vendor/pkg/docs/api.yaml", OPENAPI);
    write(root, ".hidden/openapi.yaml", OPENAPI);
    write(root, "generated/openapi.json", r#"{"openapi": "3.1.0"}"#);
    write(root, ".gitignore", "generated/\n");

    assert_eq!(
        relatives(root),
        [
            PathBuf::from("docs/v1/api.yaml"),
            PathBuf::from("openapi.yaml"),
            PathBuf::from("service/books.openapi.yml"),
            PathBuf::from("service/swagger.json"),
            PathBuf::from("spec/catalog.json"),
        ]
    );
    let found = detect(root);
    let swagger = found
        .iter()
        .find(|f| f.relative.ends_with("swagger.json"))
        .unwrap();
    assert_eq!(swagger.format, SpecFormat::Json);
    assert_eq!(swagger.root.kind, SpecKind::Swagger);
    assert_eq!(swagger.root.version, "2.0");
    assert!(!swagger.outside_root);
    assert!(swagger.path.is_absolute());
}

#[test]
fn a_named_file_without_a_root_key_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "openapi.json",
        r#"{"name": "a package manifest"}"#,
    );
    assert!(detect(dir.path()).is_empty());
}

#[test]
fn the_fixture_specs_are_found() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let found = relatives(&root);
    for expected in [
        "spec/bookshelf/openapi.yaml",
        "spec/swagger/swagger.json",
        "spec/broken/bad-refs.yaml",
        "spec/broken/unsupported-version.yaml",
    ] {
        assert!(
            found.contains(&PathBuf::from(expected)),
            "{expected}: {found:?}"
        );
    }
    assert!(!found.contains(&PathBuf::from("spec/broken/not-a-spec.yaml")));
    assert!(!found.contains(&PathBuf::from("spec/bookshelf/schemas/book.yaml")));
}
