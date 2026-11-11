//! Workspace discovery: request files, env files, ignore rules and file flags.

use std::path::{Path, PathBuf};

use relay_core::workspace::{EnvFileKind, scan};

const REQUEST: &str = "GET http://localhost/\n";

fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    for (file, content) in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, content).expect("write");
    }
    (temp, root)
}

fn relative(paths: impl IntoIterator<Item = PathBuf>, root: &Path) -> Vec<String> {
    paths
        .into_iter()
        .map(|p| {
            p.strip_prefix(root)
                .expect("below root")
                .display()
                .to_string()
        })
        .collect()
}

#[test]
fn finds_request_files_sorted_and_skips_ignored_folders() {
    let (_temp, root) = tree(&[
        ("b.rest", REQUEST),
        ("api/a.http", REQUEST),
        ("api/notes.txt", "x"),
        ("node_modules/lib/x.http", REQUEST),
        ("vendor/acme/x.http", REQUEST),
        ("target/x.http", REQUEST),
        ("var/cache/x.http", REQUEST),
        (".ddev/x.http", REQUEST),
        (".git/x.http", REQUEST),
        ("build/x.http", REQUEST),
        ("api/local.http", REQUEST),
        (".gitignore", "build/\nlocal.http\n"),
    ]);

    let scan = scan(&root);

    assert_eq!(scan.root, root);
    assert_eq!(
        relative(scan.files.iter().map(|f| f.path.clone()), &root),
        ["api/a.http", "b.rest"]
    );
    assert_eq!(scan.files[0].relative, Path::new("api/a.http"));
}

#[test]
fn nested_gitignore_files_apply_below_their_folder() {
    let (_temp, root) = tree(&[
        ("api/a.http", REQUEST),
        ("api/scratch.http", REQUEST),
        ("api/.gitignore", "scratch.http\n"),
        ("scratch.http", REQUEST),
    ]);

    let scan = scan(&root);

    assert_eq!(
        relative(scan.files.iter().map(|f| f.path.clone()), &root),
        ["api/a.http", "scratch.http"]
    );
}

#[test]
fn an_empty_folder_has_no_files() {
    let (_temp, root) = tree(&[]);

    let scan = scan(&root);

    assert!(scan.files.is_empty());
    assert!(scan.env_files.is_empty());
}

#[test]
fn lists_env_files_and_flags_private_ones_git_does_not_ignore() {
    let (_temp, root) = tree(&[
        ("http-client.env.json", "{}"),
        ("http-client.private.env.json", "{}"),
        ("api/a.http", REQUEST),
        ("api/http-client.private.env.json", "{}"),
        ("api/.gitignore", "http-client.private.env.json\n"),
        ("node_modules/http-client.private.env.json", "{}"),
    ]);

    let scan = scan(&root);

    let listed: Vec<_> = scan
        .env_files
        .iter()
        .map(|f| (f.relative.display().to_string(), f.kind, f.gitignored))
        .collect();
    assert_eq!(
        listed,
        [
            (
                "api/http-client.private.env.json".to_owned(),
                EnvFileKind::Private,
                true
            ),
            (
                "http-client.env.json".to_owned(),
                EnvFileKind::Public,
                false
            ),
            (
                "http-client.private.env.json".to_owned(),
                EnvFileKind::Private,
                false
            ),
        ]
    );
    assert_eq!(
        relative(scan.unprotected_private_env_files(), &root),
        ["http-client.private.env.json"]
    );
}

#[cfg(unix)]
#[test]
fn flags_read_only_files() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_temp, root) = tree(&[("a.http", REQUEST), ("b.http", REQUEST)]);
    std::fs::set_permissions(root.join("b.http"), std::fs::Permissions::from_mode(0o444))
        .expect("chmod");

    let scan = scan(&root);

    let flags: Vec<_> = scan.files.iter().map(|f| f.read_only).collect();
    assert_eq!(flags, [false, true]);
}

#[cfg(unix)]
#[test]
fn symlinks_to_files_outside_the_root_count_as_outside() {
    let (_outside_temp, outside) = tree(&[("elsewhere.http", REQUEST)]);
    let (_temp, root) = tree(&[("a.http", REQUEST), ("sub/b.http", REQUEST)]);
    std::os::unix::fs::symlink(outside.join("elsewhere.http"), root.join("linked.http"))
        .expect("symlink outside");
    std::os::unix::fs::symlink(root.join("a.http"), root.join("alias.http"))
        .expect("symlink inside");
    std::os::unix::fs::symlink(&root, root.join("loop")).expect("symlink to root");
    std::os::unix::fs::symlink(root.join("missing.http"), root.join("broken.http"))
        .expect("broken symlink");

    let scan = scan(&root);

    let listed: Vec<_> = scan
        .files
        .iter()
        .map(|f| (f.relative.display().to_string(), f.outside_root))
        .collect();
    assert_eq!(
        listed,
        [
            ("a.http".to_owned(), false),
            ("alias.http".to_owned(), false),
            ("linked.http".to_owned(), true),
            ("sub/b.http".to_owned(), false),
        ]
    );
}

#[test]
fn shared_ignore_list_covers_the_concept_and_cli_folders() {
    use relay_core::workspace::is_ignored_name;
    for name in [
        "node_modules",
        "vendor",
        "target",
        "var",
        ".git",
        ".ddev",
        ".idea",
    ] {
        assert!(is_ignored_name(name), "{name}");
    }
    assert!(!is_ignored_name("api"));
    assert!(!is_ignored_name("a.http"));
}

#[test]
fn scan_result_serializes_in_camel_case() {
    let (_temp, root) = tree(&[("a.http", REQUEST)]);

    let json = serde_json::to_value(scan(&root)).expect("serialize");

    let file = &json["files"][0];
    assert_eq!(file["relative"], "a.http");
    assert_eq!(file["readOnly"], false);
    assert_eq!(file["outsideRoot"], false);
    assert!(json["envFiles"].is_array());
}
