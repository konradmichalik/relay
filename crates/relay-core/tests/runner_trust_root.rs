//! Each file is checked against its own trust root (concept §8.2.1, §12.1).

#[path = "runner_support/mod.rs"]
mod support;

use support::{error_kind, options, run, start_echo, write};

const POST: &str = "POST {{host}}/x\nContent-Type: text/plain\n\n";

fn repo(dir: &std::path::Path) -> std::path::PathBuf {
    std::fs::create_dir_all(dir.join(".git")).expect("git marker");
    dir.canonicalize().expect("repo")
}

#[tokio::test]
async fn vendored_file_cannot_read_project_files() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo(temp.path());
    write(&root, "secret.txt", "secret");
    let http = write(
        &root,
        "vendor/acme/pkg/x.http",
        &format!("{POST}< ../../../secret.txt\n"),
    );

    let summary = run(options(&root, &host), &[http]).await.expect("run");

    assert_eq!(
        error_kind(&summary, 0),
        Some("resolve.path_outside_workspace")
    );
}

#[tokio::test]
async fn project_file_reads_a_body_elsewhere_in_the_repo() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo(temp.path());
    write(&root, "bodies/b.txt", "body");
    let http = write(&root, "api/x.http", &format!("{POST}< ../bodies/b.txt\n"));

    let summary = run(options(&root, &host), &[http]).await.expect("run");

    assert_eq!(error_kind(&summary, 0), None, "{summary:#?}");
}

#[tokio::test]
async fn files_from_two_repos_each_use_their_own_root() {
    let host = start_echo().await;
    let temp = tempfile::tempdir().expect("tempdir");
    let first = repo(&temp.path().join("one"));
    let second = repo(&temp.path().join("two"));
    let a = write(&first, "a.http", "GET {{host}}/a\n");
    write(&second, "data/b.txt", "body");
    let b = write(&second, "api/b.http", &format!("{POST}< ../data/b.txt\n"));

    let summary = run(options(&first, &host), &[a, b]).await.expect("run");

    assert_eq!(error_kind(&summary, 0), None, "{summary:#?}");
    assert_eq!(error_kind(&summary, 1), None, "{summary:#?}");
}
