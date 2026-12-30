//! Integration tests for the public fingerprint key contract.

use navigate_core::fingerprint::fingerprint_key;

#[test]
fn windows_separators_and_case_become_canonical() {
    assert_eq!(
        fingerprint_key("C:\\Users\\You\\file.txt"),
        "c:/users/you/file.txt"
    );
}

#[test]
fn mixed_separators_and_case_collapse_to_one_key() {
    assert_eq!(
        fingerprint_key("C:\\Proj//Src\\main.rs"),
        "c:/proj/src/main.rs"
    );
}

#[test]
fn relative_windows_path_uses_forward_slashes() {
    assert_eq!(fingerprint_key("a\\b\\c.txt"), "a/b/c.txt");
}

#[test]
fn duplicate_slashes_collapse() {
    assert_eq!(fingerprint_key("a///b//c"), "a/b/c");
}

#[test]
fn trailing_slash_is_stripped_but_root_is_kept() {
    assert_eq!(fingerprint_key("a/b/"), "a/b");
    assert_eq!(fingerprint_key("/"), "/");
    assert_eq!(fingerprint_key("c:/"), "c:");
}

#[test]
fn non_ascii_letters_are_not_lowercased() {
    // The contract lowercases ASCII letters only.
    assert_eq!(fingerprint_key("Ä/Ö/Ü"), "Ä/Ö/Ü");
}

#[test]
fn distinct_paths_do_not_collide() {
    let pairs = [
        ("a/b", "a/c"),
        ("a/b", "ab"),
        ("a/b", "a/bc"),
        ("a/b/c", "a/b"),
        ("c:/a", "c:/b"),
    ];

    for (left, right) in pairs {
        assert_ne!(
            fingerprint_key(left),
            fingerprint_key(right),
            "{left} and {right} produced the same key"
        );
    }
}
