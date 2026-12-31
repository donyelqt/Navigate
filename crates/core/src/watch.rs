//! Per-root watchers with a 500 ms debounce.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::change::{apply_change, ApplyError, Change};
use crate::fingerprint::fingerprint_key;
use crate::scan::SyncStats;
use crate::store::Store;
use crate::sweep::sweep;

/// Debounce window for watcher event coalescing.
pub const DEBOUNCE: Duration = Duration::from_millis(500);

/// A per-root watcher.
///
/// The watcher coalesces raw changes before they reach the queue: at
/// most one change per path is emitted, the last one in arrival order.
pub struct RootWatcher {
    root: PathBuf,
}

impl RootWatcher {
    /// Create a watcher for `root`.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The watched root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Feed raw changes and receive the debounced ones.
    pub fn feed(&mut self, changes: Vec<Change>) -> Vec<Change> {
        debounce(changes)
    }
}

/// Coalesce changes: at most one change per path, the last one in
/// arrival order. Paths are compared by fingerprint key, so Windows
/// and POSIX forms of the same path collapse.
pub fn debounce(changes: Vec<Change>) -> Vec<Change> {
    let mut last: HashMap<String, Change> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for change in changes {
        let key = fingerprint_key(&change.path().to_string_lossy());
        if !last.contains_key(&key) {
            order.push(key.clone());
        }
        last.insert(key, change);
    }
    order
        .into_iter()
        .filter_map(|key| last.remove(&key))
        .collect()
}

/// A watcher seam.
///
/// `RootWatcher` implements this; tests can inject a failing watcher.
pub trait Watcher {
    /// Feed raw changes and receive the debounced ones.
    fn feed(&mut self, changes: Vec<Change>) -> Vec<Change>;
}

impl Watcher for RootWatcher {
    fn feed(&mut self, changes: Vec<Change>) -> Vec<Change> {
        debounce(changes)
    }
}

/// Reconcile pending changes, then sweep the roots.
///
/// Pending changes are replayed through the idempotent change path.
/// The watcher is then fed the pending changes; if feeding panics
/// (watcher failure), reconcile degrades to sweep-only, because
/// the sweep is the source of truth.
pub fn reconcile(
    store: &Store,
    roots: &[PathBuf],
    pending: Vec<Change>,
    watcher: &mut dyn Watcher,
) -> Result<Vec<SyncStats>, ApplyError> {
    for change in &pending {
        apply_change(store, change)?;
    }
    let fed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        watcher.feed(pending.clone())
    }));
    if let Ok(changes) = fed {
        for change in changes {
            apply_change(store, &change)?;
        }
    }
    sweep(store, roots).map_err(ApplyError::Db)
}
