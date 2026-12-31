//! Task 23 reconcile tests.

use std::path::Path;

use navigate_core::change::Change;
use navigate_core::fingerprint::fingerprint_key;
use navigate_core::store::{open, Store};
use navigate_core::watch::{reconcile, RootWatcher, Watcher};
use tempfile::TempDir;

fn open_temp() -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let db_dir = TempDir::new().expect("temp db dir");
    let store = open(&db_dir.path().join("index.db")).expect("open store");
    (dir, store)
}

fn key_of(path: &Path) -> String {
    fingerprint_key(&path.to_string_lossy())
}

fn count(store: &Store, table: &str, path: &str) -> i64 {
    let sql = format!("SELECT COUNT(*) FROM {} WHERE path = ?1", table);
    let mut stmt = store.connection().prepare(&sql).expect("prepare");
    stmt.query_row(rusqlite::params![path], |row| row.get(0))
        .expect("count")
}

struct ThrowingWatcher;

impl Watcher for ThrowingWatcher {
    fn feed(&mut self, _changes: Vec<Change>) -> Vec<Change> {
        panic!("watcher failed")
    }
}

#[test]
fn throwing_watcher_degrades_to_sweep_only() {
    let (dir, store) = open_temp();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let roots = vec![dir.path().to_path_buf()];
    let mut throwing = ThrowingWatcher;
    reconcile(&store, &roots, vec![], &mut throwing).expect("reconcile");
    assert_eq!(count(&store, "files", &key_of(&path)), 1);
}

#[test]
fn double_reconciliation_changes_nothing() {
    let (dir, store) = open_temp();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let roots = vec![dir.path().to_path_buf()];
    let mut watcher = RootWatcher::new(dir.path().to_path_buf());
    reconcile(&store, &roots, vec![], &mut watcher).expect("first reconcile");
    assert_eq!(count(&store, "files", &key_of(&path)), 1);
    let mut watcher = RootWatcher::new(dir.path().to_path_buf());
    let second = reconcile(&store, &roots, vec![], &mut watcher).expect("second reconcile");
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].upserts, 0);
    assert_eq!(second[0].removals, 0);
    assert_eq!(count(&store, "files", &key_of(&path)), 1);
}

#[test]
fn partial_queue_converges() {
    let (dir, store) = open_temp();
    let a = dir.path().join("a.txt");
    std::fs::write(&a, "hello").expect("write");
    let b = dir.path().join("b.txt");
    std::fs::write(&b, "world").expect("write");
    let roots = vec![dir.path().to_path_buf()];
    let pending = vec![Change::Created(a.clone())];
    let mut watcher = RootWatcher::new(dir.path().to_path_buf());
    reconcile(&store, &roots, pending, &mut watcher).expect("reconcile");
    assert_eq!(count(&store, "files", &key_of(&a)), 1);
    assert_eq!(count(&store, "files", &key_of(&b)), 1);
}

#[test]
fn sweep_caught_event_is_indexed() {
    let (dir, store) = open_temp();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    let roots = vec![dir.path().to_path_buf()];
    let mut watcher = RootWatcher::new(dir.path().to_path_buf());
    reconcile(&store, &roots, vec![], &mut watcher).expect("reconcile");
    assert_eq!(count(&store, "files", &key_of(&path)), 1);
}
