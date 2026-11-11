//! External-change decision (concept §6.3).

use relay_core::workspace::{ContentHash, ExternalChange, external_change};

#[test]
fn same_content_on_disk_is_unchanged_even_with_unsaved_edits() {
    let loaded = ContentHash::of(b"GET http://a/\n");

    assert_eq!(
        external_change(&loaded, false, b"GET http://a/\n"),
        ExternalChange::Unchanged
    );
    assert_eq!(
        external_change(&loaded, true, b"GET http://a/\n"),
        ExternalChange::Unchanged
    );
}

#[test]
fn a_clean_buffer_reloads_silently() {
    let loaded = ContentHash::of(b"GET http://a/\n");

    assert_eq!(
        external_change(&loaded, false, b"GET http://b/\n"),
        ExternalChange::ReloadSilently
    );
}

#[test]
fn unsaved_edits_against_a_new_disk_version_conflict() {
    let loaded = ContentHash::of(b"GET http://a/\n");

    assert_eq!(
        external_change(&loaded, true, b"GET http://b/\n"),
        ExternalChange::Conflict
    );
}

#[test]
fn hashes_compare_by_content_and_serialize_as_hex() {
    assert_eq!(ContentHash::of(b"x"), ContentHash::of(b"x"));
    assert_ne!(ContentHash::of(b"x"), ContentHash::of(b"y"));

    let json = serde_json::to_value(ContentHash::of(b"")).expect("serialize");
    assert_eq!(
        json,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        serde_json::to_value(ExternalChange::ReloadSilently).expect("serialize"),
        "reloadSilently"
    );
}
