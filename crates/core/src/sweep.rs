//! Periodic fingerprint sweep.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::scan::{scan_options, sync_scan, ScanOptions, SyncStats};
use crate::store::Store;

/// Default sweep interval: 15 minutes.
pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(15 * 60 * 1000);

/// Run one sweep pass over `roots`.
///
/// Each root is rescanned and reconciled through the same idempotent
/// upsert/remove path as a scan, so a file the watcher missed is
/// indexed, a deleted file is removed, and an unchanged root is a
/// no-op. Roots are bounded by the caller's list; paths outside the
/// given roots are never touched.
pub fn sweep(store: &Store, roots: &[PathBuf]) -> rusqlite::Result<Vec<SyncStats>> {
    let mut reports = Vec::new();
    for root in roots {
        let options = ScanOptions::new(root.to_path_buf(), usize::MAX, usize::MAX);
        let entries = scan_options(&options)?;
        let stats = sync_scan(store, root, &entries)?;
        reports.push(stats);
    }
    Ok(reports)
}

/// Returns true when a sweep is due at `now`.
///
/// A sweep is due when at least `interval` has passed since `last`.
pub fn is_due(last: Instant, interval: Duration, now: Instant) -> bool {
    now.duration_since(last) >= interval
}

/// Run the sweep for `roots` if one is due at `now`.
///
/// When no sweep is due, returns an empty report so callers can loop
/// cheaply; the injected clock is the only timing source.
pub fn sweep_due(
    store: &Store,
    roots: &[PathBuf],
    interval: Duration,
    last: Instant,
    now: Instant,
) -> rusqlite::Result<Vec<SyncStats>> {
    if !is_due(last, interval, now) {
        return Ok(Vec::new());
    }
    sweep(store, roots)
}
