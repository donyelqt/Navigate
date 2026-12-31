//! Filesystem change events and a bounded change queue.

use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fingerprint::fingerprint_key;
use crate::scan::FileEntry;
use crate::store::{FileRecord, Store};

/// A filesystem change for one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Created(PathBuf),
    Changed(PathBuf),
    Removed(PathBuf),
}

impl Change {
    /// The path this change refers to.
    pub fn path(&self) -> &Path {
        match self {
            Change::Created(path) | Change::Changed(path) | Change::Removed(path) => path,
        }
    }
}

/// Errors from applying one change to a store.
#[derive(Debug)]
pub enum ApplyError {
    Io(io::Error),
    Db(rusqlite::Error),
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApplyError::Io(err) => write!(f, "io error: {err}"),
            ApplyError::Db(err) => write!(f, "store error: {err}"),
        }
    }
}

impl std::error::Error for ApplyError {}

/// A bounded queue of pending changes.
///
/// `push` returns false when the queue is full, so a slow consumer
/// backpressures the producer. `drain` returns the pending changes in
/// first-in-first-out order.
#[derive(Debug, Clone, Default)]
pub struct ChangeQueue {
    capacity: usize,
    pending: VecDeque<Change>,
}

impl ChangeQueue {
    /// Create a queue that accepts at most `capacity` pending changes.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            pending: VecDeque::new(),
        }
    }

    /// Push one change if the queue has room.
    pub fn push(&mut self, change: Change) -> bool {
        if self.pending.len() >= self.capacity {
            return false;
        }
        self.pending.push_back(change);
        true
    }

    /// Drain and return the pending changes in FIFO order.
    pub fn drain(&mut self) -> Vec<Change> {
        self.pending.drain(..).collect()
    }

    /// Number of pending changes.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// True when nothing is pending.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

/// Apply one change to the store.
///
/// `Removed` deletes the row for the path (a missing row is a no-op).
/// `Created` and `Changed` upsert the file's current metadata; a path
/// that does not exist is a no-op. Upserts are idempotent, so replaying
/// the same change does not duplicate rows.
pub fn apply_change(store: &Store, change: &Change) -> Result<(), ApplyError> {
    match change {
        Change::Removed(path) => {
            let key = fingerprint_key(&path.to_string_lossy());
            store.remove_file(&key).map_err(ApplyError::Db)?;
        }
        _ => {
            let path = change.path();
            let meta = match fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(err) => return Err(ApplyError::Io(err)),
            };
            if !meta.is_file() {
                return Ok(());
            }
            let entry =
                FileEntry::from_metadata(path.to_path_buf(), &meta).map_err(ApplyError::Io)?;
            let record = FileRecord {
                path: entry.path.to_string_lossy().into_owned(),
                name: entry.name.clone(),
                ext: entry.ext.clone(),
                size_bytes: entry.size_bytes,
                mtime_ns: entry.mtime_ns,
                kind: entry.kind.clone(),
                content_indexed: false,
                extract_version: 0,
                status: "indexed".into(),
                content: None,
            };
            store.upsert_file(&record).map_err(ApplyError::Db)?;
        }
    }
    Ok(())
}
