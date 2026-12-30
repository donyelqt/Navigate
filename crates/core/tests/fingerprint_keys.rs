//! Integration tests for the public fingerprint key contract.

use navigate_core::fingerprint::fingerprint_key;

#[test]
fn canonicalizes_windows_separators_and_case() {
    assert_eq!(
        fingerprint_key("C:\\Users\\You\\file.txt"),
        "c:/users/you/file.txt"
    );
}

#[test]
fn collapses_duplicate_separators() {
    assert_eq!(fingerprint_key("a///b//c"), "a/b/c");
}

#[test]
fn strips_trailing_separator_but_keeps_root() {
    assert_eq!(fingerprint_key("a/b/"), "a/b");
    assert_eq!(fingerprint_key("/"), "/");
    assert_eq!(fingerprint_key("c:/"), "c:");
}

#[test]
fn is_idempotent() {
    let once = fingerprint_key("D:\\Proj\\src//main.rs");
    assert_eq!(fingerprint_key(&once), once);
}

#[test]
fn trailing_separator_does_not_change_the_key() {
    assert_eq!(fingerprint_key("a/b/"), fingerprint_key("a/b"));
}

#[test]
fn different_paths_do_not_collide() {
    assert_ne!(fingerprint_key("a/b"), fingerprint_key("a/c"));
}
