//! Values the app's missing-variable action writes into the private env file.

use std::path::Path;

use relay_core::env::{private_env_target, save_private_value};

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("dir");
    }
    std::fs::write(path, text).expect("write");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read")
}

#[test]
fn the_private_file_of_the_nearest_public_file_is_the_target() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::create_dir(root.join(".git")).expect("repository");
    write(&root.join("http-client.env.json"), "{}");
    write(&root.join("api/http-client.env.json"), "{}");
    write(&root.join("api/books/list.http"), "GET http://h\n");

    let target = private_env_target(&root.join("api/books/list.http"), &root);

    assert_eq!(target, root.join("api/http-client.private.env.json"));
}

#[test]
fn an_existing_private_file_the_lookup_finds_is_used() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::create_dir(root.join(".git")).expect("repository");
    write(&root.join("api/http-client.env.json"), "{}");
    write(&root.join("http-client.private.env.json"), "{}");
    write(&root.join("api/list.http"), "GET http://h\n");

    let target = private_env_target(&root.join("api/list.http"), &root);

    assert_eq!(target, root.join("http-client.private.env.json"));
}

#[test]
fn without_env_files_the_target_is_in_the_fallback_folder() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::create_dir(root.join(".git")).expect("repository");
    write(&root.join("api/list.http"), "GET http://h\n");

    let target = private_env_target(&root.join("api/list.http"), &root);

    assert_eq!(target, root.join("http-client.private.env.json"));
}

#[test]
fn a_new_file_is_created_with_the_environment() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = temp.path().join("http-client.private.env.json");

    save_private_value(&file, "local", "token", "abc").expect("saved");

    assert_eq!(
        read(&file),
        "{\n  \"local\": {\n    \"token\": \"abc\"\n  }\n}\n"
    );
}

#[test]
fn existing_keys_keep_their_order_and_values() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = temp.path().join("http-client.private.env.json");
    write(
        &file,
        r#"{"zeta": {"b": 1, "a": {"y": 2, "x": [3]}}, "local": {"user": "u", "token": "old", "apple": true}}"#,
    );

    save_private_value(&file, "local", "token", "new").expect("replaced");
    save_private_value(&file, "local", "password", "pw").expect("added");
    save_private_value(&file, "alpha", "key", "k").expect("new environment");

    assert_eq!(
        read(&file),
        "{\n  \"zeta\": {\n    \"b\": 1,\n    \"a\": {\n      \"y\": 2,\n      \"x\": [\n        3\n      ]\n    }\n  },\n  \"local\": {\n    \"user\": \"u\",\n    \"token\": \"new\",\n    \"apple\": true,\n    \"password\": \"pw\"\n  },\n  \"alpha\": {\n    \"key\": \"k\"\n  }\n}\n"
    );
}

#[test]
fn invalid_files_and_names_are_refused_without_writing() {
    let temp = tempfile::tempdir().expect("tempdir");
    let broken = temp.path().join("broken.json");
    write(&broken, "{ not json");
    let scalar = temp.path().join("scalar.json");
    write(&scalar, r#"{"local": "text"}"#);

    let invalid = save_private_value(&broken, "local", "token", "x").expect_err("invalid");
    let not_object = save_private_value(&scalar, "local", "token", "x").expect_err("scalar");
    let empty = save_private_value(&scalar, "local", "", "x").expect_err("empty");
    let braces = save_private_value(&scalar, "local", "a{b", "x").expect_err("braces");
    let closing = save_private_value(&scalar, "local", "a}", "x").expect_err("braces");

    assert_eq!(invalid.kind(), "usage.invalid_env_file");
    assert_eq!(not_object.kind(), "usage.invalid_env_file");
    for error in [empty, braces, closing] {
        assert_eq!(error.kind(), "usage.invalid_variable_name");
    }
    assert_eq!(read(&broken), "{ not json");
    assert_eq!(read(&scalar), r#"{"local": "text"}"#);
}

#[test]
fn error_messages_never_contain_the_value() {
    let temp = tempfile::tempdir().expect("tempdir");
    let scalar = temp.path().join("scalar.json");
    write(&scalar, r#"{"local": "text"}"#);
    let missing_dir = temp.path().join("nope/http-client.private.env.json");

    let errors = [
        save_private_value(&scalar, "local", "token", "hidden-value-1").expect_err("scalar"),
        save_private_value(&missing_dir, "local", "token", "hidden-value-1").expect_err("io"),
    ];

    for error in errors {
        assert!(!error.to_string().contains("hidden-value-1"), "{error}");
    }
}

#[cfg(unix)]
mod modes {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777
    }

    #[test]
    fn a_new_private_file_is_readable_by_its_owner_only() {
        let temp = tempfile::tempdir().expect("tempdir");
        let file = temp.path().join("http-client.private.env.json");

        save_private_value(&file, "local", "token", "hidden-value-1").expect("save");

        assert_eq!(mode(&file), 0o600);
    }

    #[test]
    fn saving_keeps_the_mode_the_user_gave_the_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let file = temp.path().join("http-client.private.env.json");
        write(&file, "{}");
        for chosen in [0o600, 0o640] {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(chosen))
                .expect("chmod");

            save_private_value(&file, "local", "token", "hidden-value-1").expect("save");

            assert_eq!(mode(&file), chosen);
        }
    }
}
