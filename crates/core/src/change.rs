//! Filesystem change events and a bounded change queue.

use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fingerprint::fingerprint_key;
use crate::logging;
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

/// Errors from creating a change queue.
#[derive(Debug)]
pub enum QueueError {
    /// Zero capacity cannot accept any change.
    ZeroCapacity,
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueueError::ZeroCapacity => write!(f, "queue capacity must be greater than zero"),
        }
    }
}

impl std::error::Error for QueueError {}

/// A bounded queue of pending changes.
///
/// `push` returns false when the queue is full, so a slow consumer
/// backpressures the producer. `drain` returns the pending changes in
/// first-in-first-out order.
#[derive(Debug, Clone)]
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

    /// Create a queue, rejecting zero capacity with a typed error.
    pub fn try_new(capacity: usize) -> Result<Self, QueueError> {
        if capacity == 0 {
            return Err(QueueError::ZeroCapacity);
        }
        Ok(Self::new(capacity))
    }

    /// Push one change if the queue has room.
    ///
    /// A full queue drops the new change and logs a redacted `queue_full`
    /// guard. The producer must handle the false return.
    pub fn push(&mut self, change: Change) -> bool {
        if self.pending.len() >= self.capacity {
            logging::emit(&logging::guard(
                "change",
                "queue_full",
                None,
                Some(change.path()),
                0,
            ));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::open;
    use std::io::Write;
    use std::sync::{Arc, Mutex, OnceLock};
    use tempfile::TempDir;

    struct ArcSink(Arc<Mutex<Vec<u8>>>);

    impl Write for ArcSink {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("sink lock").extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    static CAPTURE_LOCK: Mutex<()> = Mutex::new(());
    static COUNT: OnceLock<u64> = OnceLock::new();

    fn capture_logs<F: FnOnce()>(f: F) -> String {
        let _guard = CAPTURE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let sink = Arc::new(Mutex::new(Vec::new()));
        logging::set_capture_sink(Box::new(ArcSink(sink.clone())));
        f();
        logging::clear_capture_sink();
        let bytes = sink.lock().expect("sink bytes").clone();
        String::from_utf8(bytes).expect("utf8 logs")
    }

    fn marker(tag: &str) -> String {
        let n = *COUNT.get_or_init(|| 1);
        format!("UNIQUE-30b-{}-{tag}-{}", std::process::id(), n)
    }

    fn open_store() -> (TempDir, Store) {
        let dir = TempDir::new().expect("temp dir");
        let store = open(&dir.path().join("index.db")).expect("open store");
        (dir, store)
    }

    fn seed_metadata(store: &Store, path: &Path) {
        let record = FileRecord {
            path: fingerprint_key(&path.to_string_lossy()),
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            ext: Some("txt".to_string()),
            size_bytes: 3,
            mtime_ns: 100,
            kind: "file".to_string(),
            content_indexed: false,
            extract_version: 0,
            status: "indexed".to_string(),
            content: None,
        };
        store.upsert_file(&record).expect("seed metadata");
    }

    fn count(store: &Store, path: &Path) -> i64 {
        let key = fingerprint_key(&path.to_string_lossy());
        let mut statement = store
            .connection()
            .prepare("SELECT count(*) FROM files WHERE path = ?1")
            .expect("prepare");
        let count: i64 = statement.query_row([key], |row| row.get(0)).expect("count");
        count
    }

    #[test]
    fn removed_deletes_the_row_even_when_the_path_exists() {
        let (dir, store) = open_store();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "hello").expect("write");
        seed_metadata(&store, &path);

        apply_change(&store, &Change::Removed(path.clone())).expect("removed");

        assert_eq!(count(&store, &path), 0);
    }

    #[test]
    fn queue_full_logs_redacted() {
        let mut queue = ChangeQueue::new(1);
        assert!(queue.push(Change::Created(PathBuf::from("/a"))));
        let marker = marker("queue");
        let logs = capture_logs(|| {
            assert!(!queue.push(Change::Created(PathBuf::from(format!("/{marker}/b.txt")))));
        });
        assert!(logs.contains(r#""phase":"queue_full""#), "logs: {logs}");
        assert!(!logs.contains(&marker), "logs leaked: {logs}");
    }

    #[test]
    fn try_new_rejects_zero_capacity() {
        assert!(matches!(
            ChangeQueue::try_new(0),
            Err(QueueError::ZeroCapacity)
        ));
        assert!(ChangeQueue::try_new(1).is_ok());
    }
}
