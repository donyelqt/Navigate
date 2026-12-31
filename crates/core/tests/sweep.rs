//! Task 21 sweep tests.

use std::time::{Duration, Instant};

use navigate_core::fingerprint::fingerprint_key;
use navigate_core::store::Store;
use navigate_core::sweep::{is_due, sweep, sweep_due, DEFAULT_INTERVAL};
use tempfile::TempDir;

fn count_rows(store: &Store, path: &str) -> i64 {
    let sql = "SELECT COUNT(*) FROM files WHERE path = ?1";
    let mut stmt = store.connection().prepare(sql).expect("prepare");
    stmt.query_row(rusqlite::params![path], |row| row.get(0))
        .expect("count")
}

fn store_path(path: &std::path::Path) -> String {
    fingerprint_key(&path.to_string_lossy())
}

fn open_store() -> (TempDir, Store) {
    let db_dir = TempDir::new().expect("temp db dir");
    let store = navigate_core::store::open(&db_dir.path().join("index.db")).expect("open store");
    (db_dir, store)
}

#[test]
fn default_interval_is_15_minutes() {
    assert_eq!(DEFAULT_INTERVAL, Duration::from_millis(15 * 60 * 1000));
}

#[test]
fn is_due_uses_the_injected_clock() {
    let last = Instant::now();
    let interval = Duration::from_millis(50);
    assert!(!is_due(last, interval, last + Duration::from_millis(10)));
    assert!(is_due(last, interval, last + Duration::from_millis(60)));
}

#[test]
fn sweep_catches_a_missed_event() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let (_db, store) = open_store();
    let roots = vec![dir.path().to_path_buf()];
    sweep(&store, &roots).expect("first sweep");
    assert_eq!(count_rows(&store, &store_path(&path)), 1);

    let path_b = dir.path().join("b.txt");
    std::fs::write(&path_b, "world").expect("write");
    sweep(&store, &roots).expect("second sweep");
    assert_eq!(count_rows(&store, &store_path(&path_b)), 1);
    assert_eq!(count_rows(&store, &store_path(&path)), 1);
}

#[test]
fn sweep_due_runs_only_when_due() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let (_db, store) = open_store();
    let roots = vec![dir.path().to_path_buf()];
    let last = Instant::now();
    let not_due = last + Duration::from_millis(10);
    let early =
        sweep_due(&store, &roots, Duration::from_millis(50), last, not_due).expect("sweep_due");
    assert!(early.is_empty());

    let due = last + Duration::from_millis(60);
    let late = sweep_due(&store, &roots, Duration::from_millis(50), last, due).expect("sweep_due");
    assert_eq!(late.len(), 1);
}

#[test]
fn sweep_does_not_touch_paths_outside_the_roots() {
    let dir_a = TempDir::new().expect("temp dir a");
    let dir_b = TempDir::new().expect("temp dir b");
    let path_a = dir_a.path().join("a.txt");
    std::fs::write(&path_a, "a").expect("write");
    let path_b = dir_b.path().join("b.txt");
    std::fs::write(&path_b, "b").expect("write");
    let (_db, store) = open_store();
    let roots = vec![dir_a.path().to_path_buf()];
    sweep(&store, &roots).expect("sweep");
    assert_eq!(count_rows(&store, &store_path(&path_a)), 1);
    assert_eq!(count_rows(&store, &store_path(&path_b)), 0);
}

#[test]
fn sweep_with_missing_root_errors() {
    let dir = TempDir::new().expect("temp dir");
    let (_db, store) = open_store();
    let roots = vec![dir.path().join("missing")];
    assert!(sweep(&store, &roots).is_err());
}

#[test]
fn sweep_is_idempotent() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let (_db, store) = open_store();
    let roots = vec![dir.path().to_path_buf()];
    let first = sweep(&store, &roots).expect("first sweep");
    assert_eq!(first[0].entries, 1);
    assert_eq!(first[0].upserts, 1);
    let second = sweep(&store, &roots).expect("second sweep");
    assert_eq!(second[0].entries, 1);
    assert_eq!(second[0].upserts, 0);
    assert_eq!(second[0].removals, 0);
    assert_eq!(second[0].unchanged, 1);
}
