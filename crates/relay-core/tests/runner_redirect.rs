//! Response redirects `>> path` and `>>! path` write the response body next to the `.http` file.

#[path = "runner_support/mod.rs"]
mod support;

use std::path::Path;

use relay_core::report::RunSummary;
use relay_core::runner::RunOptions;
use support::{error_kind, start_echo, write};

const BODY: &str = "GET {{host}}/echo?n=1\n\n";

async fn run_in(dir: &Path, http: &str, configure: impl FnOnce(&mut RunOptions)) -> RunSummary {
    let host = start_echo().await;
    let file = write(dir, "api.http", http);
    let mut options = support::options(dir, &host);
    configure(&mut options);
    support::run(options, &[file]).await.expect("run")
}

fn workspace() -> tempfile::TempDir {
    let temp = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(temp.path().join(".git")).expect("git marker");
    temp
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("out"))
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn new_files_get_the_next_free_numeric_suffix() {
    let temp = workspace();
    let http = format!("{BODY}>> out.json\n\n###\n{BODY}>> out.json\n\n###\n{BODY}>> out.json\n");

    let summary = run_in(temp.path(), &http, |_| {}).await;

    assert!(summary.results.iter().all(|r| r.error.is_none()));
    assert_eq!(names(temp.path()), ["out-1.json", "out-2.json", "out.json"]);
    let written = std::fs::read_to_string(temp.path().join("out.json")).expect("out");
    assert!(written.contains("\"target\":\"/echo?n=1\""), "{written}");
}

#[tokio::test]
async fn names_without_extension_get_the_suffix_at_the_end() {
    let temp = workspace();
    std::fs::write(temp.path().join("out"), "old").expect("existing");

    run_in(temp.path(), &format!("{BODY}>> out\n"), |_| {}).await;

    assert_eq!(names(temp.path()), ["out", "out-1"]);
}

#[tokio::test]
async fn overwrite_replaces_the_file() {
    let temp = workspace();
    std::fs::write(temp.path().join("out.json"), "old").expect("existing");

    run_in(temp.path(), &format!("{BODY}>>! out.json\n"), |_| {}).await;

    assert_eq!(names(temp.path()), ["out.json"]);
    let written = std::fs::read_to_string(temp.path().join("out.json")).expect("out");
    assert_ne!(written, "old");
}

#[cfg(unix)]
#[tokio::test]
async fn overwrite_replaces_a_symlink_instead_of_writing_through_it() {
    let temp = workspace();
    let outside = tempfile::tempdir().expect("outside");
    let target = outside.path().join("victim.txt");
    std::fs::write(&target, "keep").expect("victim");
    std::os::unix::fs::symlink(&target, temp.path().join("out.json")).expect("symlink");

    run_in(temp.path(), &format!("{BODY}>>! out.json\n"), |_| {}).await;

    assert_eq!(std::fs::read_to_string(&target).expect("victim"), "keep");
    let meta = std::fs::symlink_metadata(temp.path().join("out.json")).expect("meta");
    assert!(!meta.file_type().is_symlink());
}

#[tokio::test]
async fn missing_folders_are_created() {
    let temp = workspace();

    let summary = run_in(
        temp.path(),
        &format!("{BODY}>> data/deep/out.json\n"),
        |_| {},
    )
    .await;

    assert_eq!(error_kind(&summary, 0), None);
    assert!(temp.path().join("data/deep/out.json").is_file());
}

#[tokio::test]
async fn project_root_and_history_folder_are_predefined() {
    let temp = workspace();
    let http = format!(
        "{BODY}>> {{{{$projectRoot}}}}/root.json\n\n###\n{BODY}>> {{{{$historyFolder}}}}/hist.json\n"
    );
    std::fs::create_dir(temp.path().join("api")).expect("api dir");
    let host = start_echo().await;
    let file = write(&temp.path().join("api"), "api.http", &http);
    let options = support::options(temp.path(), &host);

    let summary = support::run(options, &[file]).await.expect("run");

    assert_eq!(error_kind(&summary, 0), None);
    assert_eq!(error_kind(&summary, 1), None);
    assert!(temp.path().join("root.json").is_file());
    assert!(temp.path().join(".idea/httpRequests/hist.json").is_file());
}

#[tokio::test]
async fn variables_in_the_path_are_substituted() {
    let temp = workspace();

    run_in(
        temp.path(),
        &format!("@name = out-var\n{BODY}>> {{{{name}}}}.json\n"),
        |_| {},
    )
    .await;

    assert!(temp.path().join("out-var.json").is_file());
}

#[tokio::test]
async fn targets_outside_the_workspace_are_refused() {
    let temp = workspace();
    let inner = temp.path().join("inner");
    std::fs::create_dir_all(inner.join(".git")).expect("inner repo");

    let summary = run_in(&inner, &format!("{BODY}>> ../out.json\n"), |_| {}).await;

    assert_eq!(
        error_kind(&summary, 0),
        Some("resolve.path_outside_workspace")
    );
    assert!(
        summary.results[0].response.is_none(),
        "checked before sending"
    );
    assert!(!temp.path().join("out.json").exists());
}

#[tokio::test]
async fn folders_other_tools_run_files_from_are_refused_before_sending() {
    for target in [
        ".git/config",
        ".GIT/config",
        "sub/.git/config",
        ".vscode/tasks.json",
        ".github/workflows/ci.yml",
        ".idea/workspace.xml",
        "docs/../.git/config",
        "out/.idea/httpRequests/../workspace.xml",
        ".idea/httpRequests/new/../../workspace.xml",
        ".husky/pre-commit",
        ".gitlab-ci.yml",
        ".claude/settings.json",
        ".envrc",
        "sub/.devcontainer/devcontainer.json",
        "package.json",
        "Composer.json",
        "docs/Makefile",
    ] {
        let temp = workspace();
        let marker = temp.path().join(".git/config");
        std::fs::write(&marker, "original").expect("config");
        for arrow in [">>", ">>!"] {
            let http = format!("{BODY}{arrow} {target}\n");

            let summary = run_in(temp.path(), &http, |options| {
                options.allow_outside_workspace = true;
            })
            .await;

            assert_eq!(
                error_kind(&summary, 0),
                Some("resolve.unwritable_file"),
                "{arrow} {target}"
            );
            assert!(
                summary.results[0].response.is_none(),
                "checked before sending: {arrow} {target}"
            );
            assert_eq!(
                std::fs::read_to_string(&marker).expect("config"),
                "original"
            );
        }
    }
}

#[tokio::test]
async fn outside_targets_are_written_with_the_flag() {
    let temp = workspace();
    let inner = temp.path().join("inner");
    std::fs::create_dir_all(inner.join(".git")).expect("inner repo");

    let summary = run_in(&inner, &format!("{BODY}>> ../out.json\n"), |options| {
        options.allow_outside_workspace = true;
    })
    .await;

    assert_eq!(error_kind(&summary, 0), None);
    assert!(temp.path().join("out.json").is_file());
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_folder_pointing_outside_is_refused() {
    let temp = workspace();
    let outside = tempfile::tempdir().expect("outside");
    std::os::unix::fs::symlink(outside.path(), temp.path().join("link")).expect("symlink");

    let summary = run_in(temp.path(), &format!("{BODY}>> link/out.json\n"), |_| {}).await;

    assert_eq!(
        error_kind(&summary, 0),
        Some("resolve.path_outside_workspace")
    );
    assert!(!outside.path().join("out.json").exists());
}

#[tokio::test]
async fn unwritable_targets_fail_the_request() {
    let temp = workspace();
    std::fs::write(temp.path().join("file"), "x").expect("file");

    let summary = run_in(temp.path(), &format!("{BODY}>> file/out.json\n"), |_| {}).await;

    assert_eq!(error_kind(&summary, 0), Some("resolve.unwritable_file"));
}
