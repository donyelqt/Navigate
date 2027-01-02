//! UniFFI bridge for the Android Kotlin shell.
//!
//! The Android shell stays thin: storage permission and UI live in Kotlin,
//! while scanning and search stay in `navigate-core`.

use std::path::PathBuf;

use navigate_core::scan::{scan_root, ScanOptions};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("scan failed: {reason}")]
    Scan { reason: String },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ScanSummary {
    pub files: u64,
    pub complete: bool,
}

/// Scan a folder with the same Rust scanner the desktop app uses.
///
/// Full-device access on Android is granted in Kotlin before this is called;
/// this function only reads the path it is given.
#[uniffi::export]
pub fn scan_folder(root: String) -> Result<ScanSummary, FfiError> {
    let options = ScanOptions::new(PathBuf::from(root), 64, 100_000);
    let outcome = scan_root(&options).map_err(|err| FfiError::Scan {
        reason: err.to_string(),
    })?;
    Ok(ScanSummary {
        files: outcome.entries.len() as u64,
        complete: outcome.complete,
    })
}
