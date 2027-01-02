//! Integration tests for the additive content-preserving upsert (30b unit 2).
//!
//! The default `upsert_file` keeps the metadata-only purge. Preserve accepts a
//! metadata-only record, rejects content and indexed records, and preserves
//! staged text, FTS content, and content flags. These tests exercise the public
//! API, logging, rollback, and a real caller. `Store::connection` is used only
//! for setup and oracle reads.

use std::fs;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, OnceLock};

use navigate_core::change::{apply_change, Change};
use navigate_core::fingerprint::fingerprint_key;
use navigate_core::logging;
use navigate_core::store::{open, ContentPolicy, FileRecord, Store, UpsertError};
use tempfile::TempDir;

fn marker(tag: &str) -> String {
    static COUNT: OnceLock<u64> = OnceLock::new();
    let counter = *COUNT.get_or_init(|| 1);
    format!("UNIQUE-30b-{}-{tag}-{}", std::process::id(), counter)
}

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

fn capture_logs<F: FnOnce()>(f: F) -> String {
    let _guard = CAPTURE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let sink = Arc::new(Mutex::new(Vec::new()));
    logging::set_capture_sink(Box::new(ArcSink(sink.clone())));
    f();
    logging::clear_capture_sink();
    let bytes = sink.lock().expect("sink bytes").clone();
    String::from_utf8(bytes).expect("utf8 logs")
}

fn record(
    path: &str,
    name: &str,
    size: u64,
    mtime: i64,
    content: Option<&str>,
    content_indexed: bool,
    extract_version: u32,
) -> FileRecord {
    FileRecord {
        path: path.to_string(),
        name: name.to_string(),
        ext: Some("txt".to_string()),
        size_bytes: size,
        mtime_ns: mtime,
        kind: "file".to_string(),
        content_indexed,
        extract_version,
        status: "indexed".to_string(),
        content: content.map(str::to_string),
    }
}

fn open_store() -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
    (dir, store)
}

fn scalar<T: rusqlite::types::FromSql>(store: &Store, sql: &str, path: &str) -> T {
    store
        .connection()
        .query_row(sql, rusqlite::params![path], |row| row.get(0))
        .expect("read scalar")
}

fn count(store: &Store, table: &str, path: &str) -> i64 {
    scalar(
        store,
        &format!("SELECT count(*) FROM {table} WHERE path = ?1"),
        path,
    )
}

fn match_count(store: &Store, term: &str) -> i64 {
    store
        .connection()
        .query_row(
            "SELECT count(*) FROM files_fts WHERE files_fts MATCH ?1",
            rusqlite::params![term],
            |row| row.get(0),
        )
        .expect("count match")
}

fn assert_absent(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "marker {needle:?} leaked: {haystack}"
    );
}

#[test]
fn explicit_replace_still_replaces_content() {
    let (_dir, store) = open_store();
    let seed = record(
        "/data/a.txt",
        "a.txt",
        10,
        100,
        Some("alpha stale"),
        true,
        7,
    );
    store.upsert_file(&seed).expect("seed");

    let replacement = record("/data/a.txt", "a.txt", 11, 200, Some("beta fresh"), true, 8);
    store
        .upsert_file_policy(&replacement, ContentPolicy::Replace)
        .expect("explicit replace");

    assert_eq!(
        scalar::<String>(
            &store,
            "SELECT content FROM texts WHERE path = ?1",
            "/data/a.txt"
        ),
        "beta fresh"
    );
    assert_eq!(
        scalar::<String>(
            &store,
            "SELECT content FROM files_fts WHERE path = ?1",
            "/data/a.txt"
        ),
        "beta fresh"
    );
    assert_eq!(match_count(&store, "alpha"), 0);
    assert_eq!(match_count(&store, "beta"), 1);
}

#[test]
fn preserve_rejection_logs_redacted() {
    let (_dir, store) = open_store();
    let path = format!("/data/{}-file.txt", marker("reject"));
    let content_marker = marker("content");
    let seed = record(&path, "reject.txt", 10, 100, Some("alpha stale"), true, 7);
    store.upsert_file(&seed).expect("seed");

    let logs = capture_logs(|| {
        let err = store
            .upsert_file_policy(
                &record(
                    &path,
                    "reject.txt",
                    11,
                    200,
                    Some(content_marker.as_str()),
                    false,
                    1,
                ),
                ContentPolicy::Preserve,
            )
            .expect_err("content-bearing preserve must be rejected");
        assert!(matches!(err, UpsertError::PreserveRequiresMetadataOnly));
    });

    assert!(logs.contains(r#""op":"store""#), "logs: {logs}");
    assert!(
        logs.contains(r#""phase":"preserve_reject""#),
        "logs: {logs}"
    );
    assert!(logs.contains(r#""error":"invalid""#), "logs: {logs}");
    assert_absent(&logs, &content_marker);
    assert_absent(&logs, &path);
}

#[test]
fn preserve_rolls_back_and_logs_db_failure_redacted() {
    let (_dir, store) = open_store();
    let path = "/data/a.txt";
    let seed = record(path, "a.txt", 10, 100, Some("alpha stale"), true, 7);
    store.upsert_file(&seed).expect("seed");

    store
        .connection()
        .execute_batch(
            "CREATE TABLE abort_marker (hit INTEGER);
             INSERT INTO abort_marker VALUES (1);
             CREATE TRIGGER abort_preserve BEFORE UPDATE ON files
             WHEN (SELECT hit FROM abort_marker) = 1
             BEGIN
               SELECT RAISE(ABORT, 'UNIQUE-ABORT-MARKER');
             END;",
        )
        .expect("create abort trigger");

    let before_files = scalar::<String>(
        &store,
        "SELECT name || '|' || size_bytes || '|' || mtime_ns FROM files WHERE path = ?1",
        path,
    );
    let before_text = scalar::<String>(&store, "SELECT content FROM texts WHERE path = ?1", path);
    let before_fts = scalar::<String>(
        &store,
        "SELECT content FROM files_fts WHERE path = ?1",
        path,
    );

    let logs = capture_logs(|| {
        let err = store
            .upsert_file_policy(
                &record(path, "renamed.txt", 20, 200, None, false, 7),
                ContentPolicy::Preserve,
            )
            .expect_err("trigger must abort the preserve");
        assert!(matches!(err, UpsertError::Db(_)));
    });

    assert!(
        logs.contains(r#""phase":"upsert_preserve""#),
        "logs: {logs}"
    );
    assert!(logs.contains(r#""error":"db""#), "logs: {logs}");
    assert_absent(&logs, "UNIQUE-ABORT-MARKER");
    assert_absent(&logs, path);

    assert_eq!(
        scalar::<String>(
            &store,
            "SELECT name || '|' || size_bytes || '|' || mtime_ns FROM files WHERE path = ?1",
            path
        ),
        before_files
    );
    assert_eq!(
        scalar::<String>(&store, "SELECT content FROM texts WHERE path = ?1", path),
        before_text
    );
    assert_eq!(
        scalar::<String>(
            &store,
            "SELECT content FROM files_fts WHERE path = ?1",
            path
        ),
        before_fts
    );
}

#[test]
fn default_apply_change_still_purges() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "alpha stale").expect("write");

    let store = open(&dir.path().join("index.db")).expect("open store");
    let key = fingerprint_key(&path.to_string_lossy());
    let seed = record(&key, "a.txt", 11, 100, Some("alpha stale"), true, 7);
    store.upsert_file(&seed).expect("seed");

    fs::write(&path, "beta fresh").expect("update file");
    apply_change(&store, &Change::Changed(path.clone())).expect("apply change");

    assert_eq!(count(&store, "texts", &key), 0);
    assert_eq!(match_count(&store, "alpha"), 0);
    assert_eq!(match_count(&store, "beta"), 0);
}

#[test]
fn upsert_error_display_and_from_are_total() {
    let display = UpsertError::PreserveRequiresMetadataOnly.to_string();
    assert_eq!(display, "preserve requires a metadata-only record");

    let db: UpsertError = rusqlite::Error::QueryReturnedNoRows.into();
    assert!(matches!(db, UpsertError::Db(_)));
}

#[test]
fn preserve_on_path_with_unicode_marker_keeps_text() {
    let (_dir, store) = open_store();
    let path = format!("/data/{}-\u{00e9}.txt", marker("unicode"));
    let seed = record(&path, "\u{00e9}.txt", 10, 100, Some("alpha stale"), true, 7);
    store.upsert_file(&seed).expect("seed");

    store
        .upsert_file_policy(
            &record(&path, "\u{00e9}.txt", 20, 200, None, false, 7),
            ContentPolicy::Preserve,
        )
        .expect("preserve");

    assert_eq!(
        scalar::<String>(&store, "SELECT content FROM texts WHERE path = ?1", &path),
        "alpha stale"
    );
    assert_eq!(
        scalar::<String>(
            &store,
            "SELECT content FROM files_fts WHERE path = ?1",
            &path
        ),
        "alpha stale"
    );
}
