mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{assert_round_trip, error_kinds};
use relay_core::parse_file;

fn collect_http_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_http_files(&path, found);
        } else if path
            .extension()
            .is_some_and(|ext| ext == "http" || ext == "rest")
        {
            found.push(path);
        }
    }
}

#[test]
fn every_fixture_round_trips_without_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut files = Vec::new();
    collect_http_files(&root, &mut files);
    files.sort();
    for file in files {
        let text = fs::read_to_string(&file).expect("fixture is UTF-8");
        let parsed = parse_file(&file, &text);
        assert_round_trip(&parsed, &text);
        assert!(
            !parsed.requests.is_empty(),
            "{}: no requests",
            file.display()
        );
        assert!(
            error_kinds(&parsed).is_empty(),
            "{}: {:?}",
            file.display(),
            parsed.diagnostics
        );
    }
}
