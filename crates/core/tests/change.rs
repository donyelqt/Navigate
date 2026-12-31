//! Task 22 change application tests.

use std::path::Path;

use navigate_core::change::{apply_change, Change};
use navigate_core::fingerprint::fingerprint_key;
use navigate_core::store::{open, FileRecord, Store};
use tempfile::TempDir;

fn open_temp() -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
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

fn index_file(store: &Store, path: &Path, content: &str) {
    let key = key_of(path);
    let record = FileRecord {
        path: key,
        name: path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .into_owned(),
        ext: path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned()),
        size_bytes: content.len() as u64,
        mtime_ns: 1_700_000_000_000_000_000,
        kind: "file".to_string(),
        content_indexed: true,
        extract_version: 1,
        status: "indexed".to_string(),
        content: Some(content.to_string()),
    };
    store.upsert_file(&record).expect("upsert");
}

#[test]
fn removed_change_deletes_files_texts_and_fts_rows() {
    let (dir, store) = open_temp();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello").expect("write");
    index_file(&store, &path, "hello");
    assert_eq!(count(&store, "files", &key_of(&path)), 1);
    assert_eq!(count(&store, "texts", &key_of(&path)), 1);
    assert_eq!(count(&store, "files_fts", &key_of(&path)), 1);

    apply_change(&store, &Change::Removed(path.clone())).expect("apply change");

    let key = key_of(&path);
    assert_eq!(count(&store, "files", &key), 0);
    assert_eq!(count(&store, "texts", &key), 0);
    assert_eq!(count(&store, "files_fts", &key), 0);
    let orphaned: i64 = store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM texts AS t LEFT JOIN files AS f ON f.path = t.path WHERE f.path IS NULL",
            [],
            |row| row.get(0),
        )
        .expect("count orphaned text rows");
    assert_eq!(orphaned, 0);
}

#[test]
fn rename_is_remove_old_plus_create_new_with_no_old_row() {
    let (dir, store) = open_temp();
    let old = dir.path().join("a.txt");
    std::fs::write(&old, "hello").expect("write");
    index_file(&store, &old, "hello");
    let new = dir.path().join("b.txt");
    std::fs::write(&new, "world").expect("write");

    apply_change(&store, &Change::Removed(old.clone())).expect("apply change");
    apply_change(&store, &Change::Created(new.clone())).expect("apply change");

    let old_key = key_of(&old);
    let new_key = key_of(&new);
    assert_eq!(count(&store, "files", &old_key), 0);
    assert_eq!(count(&store, "texts", &old_key), 0);
    assert_eq!(count(&store, "files_fts", &old_key), 0);
    assert_eq!(count(&store, "files", &new_key), 1);
}

#[test]
fn move_does_not_duplicate_rows() {
    let (dir, store) = open_temp();
    let old = dir.path().join("a.txt");
    std::fs::write(&old, "hello").expect("write");
    index_file(&store, &old, "hello");
    let new = dir.path().join("b.txt");
    std::fs::write(&new, "hello").expect("write");

    apply_change(&store, &Change::Removed(old.clone())).expect("apply change");
    apply_change(&store, &Change::Created(new.clone())).expect("apply change");

    let old_key = key_of(&old);
    let new_key = key_of(&new);
    assert_eq!(count(&store, "files", &old_key), 0);
    assert_eq!(count(&store, "files", &new_key), 1);
    let total: i64 = store
        .connection()
        .query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(total, 1);
}

#[test]
fn replaying_rename_changes_changes_nothing() {
    let (dir, store) = open_temp();
    let old = dir.path().join("a.txt");
    std::fs::write(&old, "hello").expect("write");
    index_file(&store, &old, "hello");
    let new = dir.path().join("b.txt");
    std::fs::write(&new, "world").expect("write");

    let changes = vec![Change::Removed(old.clone()), Change::Created(new.clone())];
    for change in &changes {
        apply_change(&store, change).expect("apply change");
    }
    let old_key = key_of(&old);
    let new_key = key_of(&new);
    assert_eq!(count(&store, "files", &old_key), 0);
    assert_eq!(count(&store, "files", &new_key), 1);

    for change in &changes {
        apply_change(&store, change).expect("replay apply change");
    }
    assert_eq!(count(&store, "files", &old_key), 0);
    assert_eq!(count(&store, "files", &new_key), 1);
}

#[test]
fn extension_change_is_remove_old_plus_create_new() {
    let (dir, store) = open_temp();
    let old = dir.path().join("a.txt");
    std::fs::write(&old, "hello").expect("write");
    index_file(&store, &old, "hello");
    let new = dir.path().join("a.md");
    std::fs::write(&new, "hello").expect("write");

    apply_change(&store, &Change::Removed(old.clone())).expect("apply change");
    apply_change(&store, &Change::Created(new.clone())).expect("apply change");

    let old_key = key_of(&old);
    let new_key = key_of(&new);
    assert_eq!(count(&store, "files", &old_key), 0);
    assert_eq!(count(&store, "texts", &old_key), 0);
    assert_eq!(count(&store, "files_fts", &old_key), 0);
    assert_eq!(count(&store, "files", &new_key), 1);
}
