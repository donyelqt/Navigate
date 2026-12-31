//! Task 20 watch and change tests.

use std::path::PathBuf;
use std::time::Duration;

use navigate_core::change::{apply_change, Change, ChangeQueue};
use navigate_core::fingerprint::fingerprint_key;
use navigate_core::store::Store;
use navigate_core::watch::{debounce, RootWatcher, DEBOUNCE};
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

#[test]
fn debounce_window_is_500_ms() {
    assert_eq!(DEBOUNCE, Duration::from_millis(500));
}

#[test]
fn debounce_keeps_last_change_per_path() {
    let a = PathBuf::from("/x/a.txt");
    let b = PathBuf::from("/x/b.txt");
    let changes = vec![
        Change::Created(a.clone()),
        Change::Changed(a.clone()),
        Change::Created(b.clone()),
    ];
    let out = debounce(changes);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0], Change::Changed(a));
    assert_eq!(out[1], Change::Created(b));
}

#[test]
fn debounce_collapses_duplicate_events_for_one_path() {
    let a = PathBuf::from("/x/a.txt");
    let changes = vec![Change::Created(a.clone()), Change::Created(a.clone())];
    let out = debounce(changes);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0], Change::Created(a));
}

#[test]
fn debounce_compares_paths_by_fingerprint_key() {
    let c1 = Change::Created(PathBuf::from("C:\\x\\a.txt"));
    let c2 = Change::Changed(PathBuf::from("C:/x/a.txt"));
    let out = debounce(vec![c1, c2.clone()]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0], c2);
}

#[test]
fn create_event_updates_index_without_polling() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let store = navigate_core::store::open(&dir.path().join("index.db")).expect("open store");
    let changes = vec![Change::Created(path.clone())];
    let mut watcher = RootWatcher::new(dir.path().to_path_buf());
    let debounced = watcher.feed(changes);
    assert_eq!(debounced.len(), 1);
    let mut queue = ChangeQueue::new(16);
    for change in debounced {
        assert!(queue.push(change));
    }
    for change in queue.drain() {
        apply_change(&store, &change).expect("apply change");
    }
    let key = store_path(&path);
    assert_eq!(count_rows(&store, &key), 1);
}

#[test]
fn duplicate_create_events_produce_one_row() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let store = navigate_core::store::open(&dir.path().join("index.db")).expect("open store");
    let changes = vec![Change::Created(path.clone()), Change::Created(path.clone())];
    let mut watcher = RootWatcher::new(dir.path().to_path_buf());
    let debounced = watcher.feed(changes);
    assert_eq!(debounced.len(), 1);
    let mut queue = ChangeQueue::new(16);
    for change in debounced {
        assert!(queue.push(change));
    }
    for change in queue.drain() {
        apply_change(&store, &change).expect("apply change");
    }
    let key = store_path(&path);
    assert_eq!(count_rows(&store, &key), 1);
}

#[test]
fn removed_event_deletes_row() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let store = navigate_core::store::open(&dir.path().join("index.db")).expect("open store");
    let mut queue = ChangeQueue::new(16);
    assert!(queue.push(Change::Created(path.clone())));
    for change in queue.drain() {
        apply_change(&store, &change).expect("apply change");
    }
    assert_eq!(count_rows(&store, &store_path(&path)), 1);
    let mut queue = ChangeQueue::new(16);
    assert!(queue.push(Change::Removed(path.clone())));
    for change in queue.drain() {
        apply_change(&store, &change).expect("apply change");
    }
    assert_eq!(count_rows(&store, &store_path(&path)), 0);
}

#[test]
fn create_for_missing_path_is_noop() {
    let dir = TempDir::new().expect("temp dir");
    let store = navigate_core::store::open(&dir.path().join("index.db")).expect("open store");
    let path = dir.path().join("missing.txt");
    let change = Change::Created(path.clone());
    apply_change(&store, &change).expect("apply change");
    assert_eq!(count_rows(&store, &store_path(&path)), 0);
}

#[test]
fn queue_is_bounded() {
    let mut queue = ChangeQueue::new(1);
    assert!(queue.push(Change::Created(PathBuf::from("/a"))));
    assert!(!queue.push(Change::Created(PathBuf::from("/b"))));
    assert_eq!(queue.len(), 1);
    assert!(!queue.is_empty());
    let drained = queue.drain();
    assert_eq!(drained.len(), 1);
}
