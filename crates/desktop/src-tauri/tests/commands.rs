//! Tests for the Tauri shell command validation.

use navigate_desktop::{validate_echo_input, MAX_ECHO_INPUT};

#[test]
fn validate_accepts_normal_input() {
    assert!(validate_echo_input("hello").is_ok());
}

#[test]
fn validate_rejects_empty_input() {
    let err = validate_echo_input("   ").unwrap_err();
    assert!(!err.ok);
    assert!(err.result.is_none());
    assert!(err.error.is_some());
}

#[test]
fn validate_rejects_long_input() {
    let text = "a".repeat(MAX_ECHO_INPUT + 1);
    assert!(validate_echo_input(&text).is_err());
}
