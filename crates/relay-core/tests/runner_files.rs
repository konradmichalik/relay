//! Folder expansion for `relay run <dir>`.

use relay_core::runner::{collect_http_files, trust_root};

#[cfg(unix)]
#[test]
fn symlinked_directories_are_not_followed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::write(root.join("a.http"), "GET http://localhost/\n").expect("write");
    std::fs::create_dir(root.join("sub")).expect("mkdir");
    std::fs::write(root.join("sub/b.rest"), "GET http://localhost/\n").expect("write");
    std::os::unix::fs::symlink(&root, root.join("loop")).expect("symlink to root");
    std::os::unix::fs::symlink(root.join("sub"), root.join("alias")).expect("symlink to sub");

    let files = collect_http_files(std::slice::from_ref(&root)).expect("collect");

    assert_eq!(files, [root.join("a.http"), root.join("sub/b.rest")]);
}

fn repo_with(files: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().canonicalize().expect("root");
    std::fs::create_dir(root.join(".git")).expect("git marker");
    for file in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, "GET http://localhost/\n").expect("write");
    }
    (temp, root)
}

#[test]
fn trust_root_is_the_nearest_repo() {
    let (_temp, root) = repo_with(&["api/deep/x.http"]);

    assert_eq!(trust_root(&root.join("api/deep/x.http")), root);
}

#[test]
fn trust_root_without_a_repo_is_the_files_folder() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path().canonicalize().expect("root").join("api");
    std::fs::create_dir(&dir).expect("mkdir");
    std::fs::write(dir.join("x.http"), "GET http://localhost/\n").expect("write");

    assert_eq!(trust_root(&dir.join("x.http")), dir);
}

#[test]
fn trust_root_of_a_vendored_file_is_its_package_folder() {
    let (_temp, root) = repo_with(&[
        "vendor/acme/pkg/x.http",
        "node_modules/lib/x.http",
        "vendor/x.http",
        "vendor/acme/node_modules/lib/sub/x.http",
    ]);

    assert_eq!(
        trust_root(&root.join("vendor/acme/pkg/x.http")),
        root.join("vendor/acme")
    );
    assert_eq!(
        trust_root(&root.join("node_modules/lib/x.http")),
        root.join("node_modules/lib")
    );
    assert_eq!(trust_root(&root.join("vendor/x.http")), root.join("vendor"));
    assert_eq!(
        trust_root(&root.join("vendor/acme/node_modules/lib/sub/x.http")),
        root.join("vendor/acme/node_modules/lib")
    );
}
