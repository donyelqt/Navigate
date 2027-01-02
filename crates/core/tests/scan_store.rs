//! Integration tests for the scanner and the metadata-only store sync.

use navigate_core::fingerprint::fingerprint_key;
use navigate_core::scan::{
    checkpoint_for, scan_files, scan_options, sync_scan, sync_scan_resumable, FileEntry,
    ScanOptions,
};
use navigate_core::store::{open, Checkpoint, FileRecord};
use rusqlite::params;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

fn write(path: impl AsRef<std::path::Path>, body: &str) {
    fs::write(path, body).expect("write fixture");
}

#[test]
fn collects_files_recursively_and_sorts_them() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("b.txt"), "b");
    write(dir.path().join("a.txt"), "a");
    fs::create_dir(dir.path().join("sub")).expect("mkdir");
    write(dir.path().join("sub").join("c.txt"), "c");

    let found = scan_files(dir.path(), 5).expect("scan");
    let names: Vec<String> = found
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["a.txt", "b.txt", "c.txt"]);
}

#[test]
fn respects_max_depth() {
    let dir = TempDir::new().expect("temp dir");
    fs::create_dir_all(dir.path().join("x").join("y")).expect("mkdir");
    write(dir.path().join("x").join("y").join("deep.txt"), "d");
    write(dir.path().join("top.txt"), "t");

    let shallow = scan_files(dir.path(), 1).expect("scan");
    assert_eq!(shallow.len(), 1);
    assert!(shallow[0].ends_with("top.txt"));

    let deep = scan_files(dir.path(), 5).expect("scan");
    assert_eq!(deep.len(), 2);
}

#[test]
fn zero_depth_finds_nothing() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("top.txt"), "t");
    assert!(scan_files(dir.path(), 0).expect("scan").is_empty());
}

#[test]
fn scan_options_store_limits_and_exclusions() {
    let mut options = ScanOptions::new(PathBuf::from("/tmp/root"), 3, 100);
    options.exclude("/tmp/root/skip");

    assert_eq!(options.root, PathBuf::from("/tmp/root"));
    assert_eq!(options.max_depth, 3);
    assert_eq!(options.max_files, 100);
    assert_eq!(options.exclusions, vec![PathBuf::from("/tmp/root/skip")]);
}

#[test]
fn file_entry_canonicalizes_path_and_reads_metadata() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("Sub").join("One.TXT");
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(&path, "hello").expect("write");
    let meta = fs::metadata(&path).expect("metadata");
    let expected = PathBuf::from(fingerprint_key(&path.to_string_lossy()));

    let entry = FileEntry::from_metadata(path, &meta).expect("entry");

    assert_eq!(entry.path, expected);
    assert_eq!(entry.name, "One.TXT");
    assert_eq!(entry.ext.as_deref(), Some("TXT"));
    assert_eq!(entry.kind, "text");
    assert_eq!(entry.size_bytes, 5);
    assert!(entry.mtime_ns > 0);
}

#[test]
fn file_entry_classifies_kinds() {
    let dir = TempDir::new().expect("temp dir");
    let cases = [("a.rs", "code"), ("b.pdf", "pdf"), ("c.bin", "binary")];

    for (name, kind) in cases {
        let path = dir.path().join(name);
        fs::write(&path, "x").expect("write");
        let meta = fs::metadata(&path).expect("metadata");
        let entry = FileEntry::from_metadata(path, &meta).expect("entry");
        assert_eq!(entry.kind, kind, "{name}");
    }
}

#[test]
fn scan_options_applies_exclusions_and_returns_typed_entries() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("keep.txt"), "k");
    write(dir.path().join("code.rs"), "c");
    fs::create_dir(dir.path().join("skip")).expect("mkdir");
    write(dir.path().join("skip").join("ignored.txt"), "i");

    let mut options = ScanOptions::new(dir.path().to_path_buf(), 5, 100);
    options.exclude(dir.path().join("skip"));

    let entries = scan_options(&options).expect("scan");
    let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();

    assert_eq!(paths.len(), 2);
    assert!(paths.iter().any(|path| path.ends_with("keep.txt")));
    assert!(paths.iter().any(|path| path.ends_with("code.rs")));
    assert!(entries.iter().any(|entry| entry.kind == "code"));
    assert!(entries
        .iter()
        .all(|entry| !entry.path.to_string_lossy().contains("/skip/")));
}

#[test]
fn scan_options_enforces_max_files() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("a.txt"), "a");
    write(dir.path().join("b.txt"), "b");
    write(dir.path().join("c.txt"), "c");

    let options = ScanOptions::new(dir.path().to_path_buf(), 5, 2);
    let error = scan_options(&options).expect_err("file limit should error");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn scan_options_zero_file_limit_is_an_error() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("a.txt"), "a");

    let options = ScanOptions::new(dir.path().to_path_buf(), 5, 0);
    let error = scan_options(&options).expect_err("zero limit should error");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn scan_options_missing_root_errors() {
    let dir = TempDir::new().expect("temp dir");
    let options = ScanOptions::new(dir.path().join("missing"), 5, 100);

    assert!(scan_options(&options).is_err());
}

#[test]
fn sync_scan_upserts_metadata_only_entries_idempotently() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.rs"), "a");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let entries = scan_options(&options).expect("scan");
    let store = open(&dir.path().join("index.db")).expect("open");

    let first = sync_scan(&store, &root, &entries).expect("first sync");
    assert_eq!(first.entries, 1);
    assert_eq!(first.upserts, 1);
    assert_eq!(first.unchanged, 0);
    assert_eq!(first.removals, 0);

    let path = entries[0].path.to_string_lossy().into_owned();
    let first_indexed_at: i64 = store
        .connection()
        .query_row(
            "SELECT indexed_at FROM files WHERE path = ?1",
            params![path.as_str()],
            |row| row.get(0),
        )
        .expect("first indexed_at");

    let second = sync_scan(&store, &root, &entries).expect("second sync");
    assert_eq!(second.entries, 1);
    assert_eq!(second.upserts, 0);
    assert_eq!(second.unchanged, 1);
    assert_eq!(second.removals, 0);

    let second_indexed_at: i64 = store
        .connection()
        .query_row(
            "SELECT indexed_at FROM files WHERE path = ?1",
            params![path.as_str()],
            |row| row.get(0),
        )
        .expect("second indexed_at");
    assert_eq!(first_indexed_at, second_indexed_at);

    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    let texts: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM texts", [], |row| row.get(0))
        .expect("count texts");
    let fts: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files_fts", [], |row| row.get(0))
        .expect("count fts");

    assert_eq!((files, texts, fts), (1, 0, 1));
}

#[test]
fn sync_scan_updates_only_the_changed_file() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.rs"), "a");
    write(root.join("b.txt"), "b");
    fs::create_dir(root.join("sub")).expect("mkdir");
    write(root.join("sub").join("c.md"), "c");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("first sync");

    write(root.join("a.rs"), "aa");
    let stats =
        sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("second sync");

    assert_eq!(stats.entries, 3);
    assert_eq!(stats.upserts, 1);
    assert_eq!(stats.unchanged, 2);
    assert_eq!(stats.removals, 0);

    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(files, 3);
}

#[test]
fn sync_scan_removes_deleted_files() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.rs"), "a");
    write(root.join("b.txt"), "b");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("first sync");

    fs::remove_file(root.join("a.rs")).expect("remove");
    let stats =
        sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("second sync");

    assert_eq!(stats.entries, 1);
    assert_eq!(stats.upserts, 0);
    assert_eq!(stats.unchanged, 1);
    assert_eq!(stats.removals, 1);

    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    let fts: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files_fts", [], |row| row.get(0))
        .expect("count fts");
    assert_eq!((files, fts), (1, 1));
}

#[test]
fn sync_scan_does_not_remove_files_outside_the_root() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    let other = dir.path().join("other");
    fs::create_dir(&root).expect("mkdir root");
    fs::create_dir(&other).expect("mkdir other");
    write(root.join("a.rs"), "a");
    write(other.join("b.rs"), "b");

    let store = open(&dir.path().join("index.db")).expect("open");
    let root_options = ScanOptions::new(root.clone(), 5, 100);
    let other_options = ScanOptions::new(other.clone(), 5, 100);
    sync_scan(&store, &root, &scan_options(&root_options).expect("scan")).expect("sync root");
    sync_scan(&store, &other, &scan_options(&other_options).expect("scan")).expect("sync other");

    let rescan = ScanOptions::new(root.clone(), 5, 100);
    let stats =
        sync_scan(&store, &root, &scan_options(&rescan).expect("scan")).expect("rescan root");

    assert_eq!(stats.removals, 0);
    assert_eq!(stats.unchanged, 1);

    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(files, 2);
}

#[test]
fn sync_scan_stores_every_metadata_field() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir root");
    fs::create_dir(root.join("Sub")).expect("mkdir");
    write(root.join("Sub").join("One.TXT"), "hello");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");
    sync_scan(&store, &root, &entries).expect("sync");

    let entry = &entries[0];
    let row: (String, Option<String>, i64, i64, String, bool, u32, String) = store
        .connection()
        .query_row(
            "SELECT name, ext, size_bytes, mtime_ns, kind, content_indexed, \
                 extract_version, status \
                 FROM files WHERE path = ?1",
            params![entry.path.to_string_lossy().to_string()],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            },
        )
        .expect("row");

    assert_eq!(row.0, entry.name);
    assert_eq!(row.1, entry.ext);
    assert_eq!(row.2, entry.size_bytes as i64);
    assert_eq!(row.3, entry.mtime_ns);
    assert_eq!(row.4, entry.kind);
    assert!(!row.5);
    assert_eq!(row.6, 0);
    assert_eq!(row.7, "indexed");
}

#[test]
fn sync_scan_treats_like_wildcards_literally() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("100%.txt"), "percent");
    write(root.join("a_b.txt"), "underscore");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("first");

    fs::remove_file(root.join("a_b.txt")).expect("remove");
    let stats = sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("second");

    assert_eq!(stats.removals, 1);
    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(files, 1);

    let remaining: String = store
        .connection()
        .query_row("SELECT path FROM files", [], |row| row.get(0))
        .expect("remaining");
    assert!(remaining.ends_with("100%.txt"));
}

#[test]
fn sync_scan_removal_scoped_to_root_not_siblings() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("my_root");
    let sibling = dir.path().join("myXroot");
    fs::create_dir(&root).expect("mkdir root");
    fs::create_dir(&sibling).expect("mkdir sibling");
    write(root.join("a_b.txt"), "root");
    write(sibling.join("keep.txt"), "sibling");

    let store = open(&dir.path().join("index.db")).expect("open");
    sync_scan(
        &store,
        &root,
        &scan_options(&ScanOptions::new(root.clone(), 5, 100)).expect("scan"),
    )
    .expect("sync root");
    sync_scan(
        &store,
        &sibling,
        &scan_options(&ScanOptions::new(sibling.clone(), 5, 100)).expect("scan"),
    )
    .expect("sync sibling");

    fs::remove_file(root.join("a_b.txt")).expect("remove");
    let stats = sync_scan(
        &store,
        &root,
        &scan_options(&ScanOptions::new(root.clone(), 5, 100)).expect("scan"),
    )
    .expect("rescan root");

    assert_eq!(stats.removals, 1);
    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(files, 1);
}

#[test]
fn sync_scan_counts_a_status_change() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");
    sync_scan(&store, &root, &entries).expect("first");

    store
        .connection()
        .execute(
            "UPDATE files SET status = 'error' WHERE path = ?1",
            params![entries[0].path.to_string_lossy().to_string()],
        )
        .expect("corrupt status");

    let stats = sync_scan(&store, &root, &entries).expect("second");

    assert_eq!(stats.upserts, 1);
    assert_eq!(stats.unchanged, 0);
}

#[test]
fn scan_options_zero_file_limit_errors_on_empty_root() {
    let dir = TempDir::new().expect("temp dir");

    let options = ScanOptions::new(dir.path().to_path_buf(), 5, 0);
    let error = scan_options(&options).expect_err("zero limit should error");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[cfg(unix)]
#[test]
fn skips_symlinks() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("real.txt"), "r");
    std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("link.txt"))
        .expect("symlink");

    let found = scan_files(dir.path(), 5).expect("scan");
    assert_eq!(found.len(), 1);
    assert!(found[0].ends_with("real.txt"));
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_root() {
    let dir = TempDir::new().expect("temp dir");
    write(dir.path().join("real.txt"), "r");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).expect("symlink");

    let err = scan_files(&link, 5).expect_err("symlinked root must be rejected");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn sync_scan_removal_scoped_to_root_with_percent_in_root() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("100%_root");
    let sibling = dir.path().join("100X_root");
    fs::create_dir(&root).expect("mkdir root");
    fs::create_dir(&sibling).expect("mkdir sibling");
    write(root.join("a.txt"), "root");
    write(sibling.join("keep.txt"), "sibling");

    let store = open(&dir.path().join("index.db")).expect("open");
    sync_scan(
        &store,
        &root,
        &scan_options(&ScanOptions::new(root.clone(), 5, 100)).expect("scan"),
    )
    .expect("sync root");
    sync_scan(
        &store,
        &sibling,
        &scan_options(&ScanOptions::new(sibling.clone(), 5, 100)).expect("scan"),
    )
    .expect("sync sibling");

    fs::remove_file(root.join("a.txt")).expect("remove");
    let stats = sync_scan(
        &store,
        &root,
        &scan_options(&ScanOptions::new(root.clone(), 5, 100)).expect("scan"),
    )
    .expect("rescan root");

    assert_eq!(stats.removals, 1);
    let files: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(files, 1);
}

#[test]
fn sync_scan_drops_text_and_content_flags_on_metadata_only_sync() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entry = scan_options(&options).expect("scan").remove(0);

    let record = FileRecord {
        path: entry.path.to_string_lossy().into_owned(),
        name: entry.name.clone(),
        ext: entry.ext.clone(),
        size_bytes: entry.size_bytes,
        mtime_ns: entry.mtime_ns,
        kind: entry.kind.clone(),
        content_indexed: true,
        extract_version: 1,
        status: "indexed".into(),
        content: Some("secret lever".into()),
    };
    store.upsert_file(&record).expect("seed");

    let stats = sync_scan(&store, &root, std::slice::from_ref(&entry)).expect("sync");

    assert_eq!(stats.upserts, 1);
    assert_eq!(stats.unchanged, 0);

    let texts: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM texts", [], |row| row.get(0))
        .expect("count texts");
    let lever_hits: i64 = store
        .connection()
        .query_row(
            "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'lever'",
            [],
            |row| row.get(0),
        )
        .expect("count fts hits");
    let (content_indexed, extract_version): (bool, u32) = store
        .connection()
        .query_row(
            "SELECT content_indexed, extract_version FROM files WHERE path = ?1",
            params![entry.path.to_string_lossy().to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("row");

    assert_eq!(texts, 0);
    assert_eq!(lever_hits, 0);
    assert!(!content_indexed);
    assert_eq!(extract_version, 0);
}

#[test]
fn resumable_scan_matches_a_cold_scan() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir root");
    fs::create_dir(root.join("sub")).expect("mkdir");
    write(root.join("a.txt"), "a");
    write(root.join("b.rs"), "b");
    write(root.join("sub").join("c.md"), "c");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");

    let first = sync_scan_resumable(&store, &root, &entries, 2).expect("first");
    assert_eq!(first.resumed_from, 0);
    assert_eq!(first.entries, 3);
    assert_eq!(first.upserts, 3);
    assert_eq!(first.unchanged, 0);
    assert_eq!(first.removals, 0);

    let second = sync_scan_resumable(&store, &root, &entries, 2).expect("second");
    assert_eq!(second.resumed_from, 0);
    assert_eq!(second.upserts, 0);
    assert_eq!(second.unchanged, 3);
    assert_eq!(second.removals, 0);
}

#[test]
fn resumable_scan_skips_a_committed_prefix() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");
    write(root.join("b.rs"), "b");
    write(root.join("c.md"), "c");
    write(root.join("d.log"), "d");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");
    sync_scan_resumable(&store, &root, &entries, 2).expect("cold");

    let root_key = fingerprint_key(&root.to_string_lossy());
    store
        .save_checkpoint(&checkpoint_for(&root_key, &entries, 2, 2))
        .expect("save checkpoint");

    let stats = sync_scan_resumable(&store, &root, &entries, 3).expect("resume");

    assert_eq!(stats.resumed_from, 2);
    assert_eq!(stats.entries, 4);
    assert_eq!(stats.upserts, 0);
    assert_eq!(stats.unchanged, 2);
    assert_eq!(stats.removals, 0);
}

#[test]
fn resumable_scan_restarts_when_the_prefix_changed() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");
    write(root.join("b.rs"), "b");
    write(root.join("c.md"), "c");
    write(root.join("d.log"), "d");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");
    sync_scan_resumable(&store, &root, &entries, 2).expect("cold");

    let root_key = fingerprint_key(&root.to_string_lossy());
    store
        .save_checkpoint(&checkpoint_for(&root_key, &entries, 2, 2))
        .expect("save checkpoint");

    write(root.join("a.txt"), "aa changed");
    let changed = scan_options(&options).expect("rescan");

    let stats = sync_scan_resumable(&store, &root, &changed, 2).expect("restart");

    assert_eq!(stats.resumed_from, 0);
    assert_eq!(stats.upserts, 1);
    assert_eq!(stats.unchanged, 3);
}

#[test]
fn resumable_scan_restarts_on_a_malformed_checkpoint() {
    let cases = [
        ("zero committed", 0usize, ""),
        ("mismatched fingerprint", 1, "deadbeef"),
        ("committed past the end", 3, "deadbeef"),
    ];
    for (label, committed, prefix_fingerprint) in cases {
        let dir = TempDir::new().expect("temp dir");
        let root = dir.path().join("files");
        fs::create_dir(&root).expect("mkdir");
        write(root.join("a.txt"), "a");
        write(root.join("b.rs"), "b");

        let options = ScanOptions::new(root.clone(), 5, 100);
        let store = open(&dir.path().join("index.db")).expect("open");
        let entries = scan_options(&options).expect("scan");

        let root_key = fingerprint_key(&root.to_string_lossy());
        store
            .save_checkpoint(&Checkpoint {
                root: root_key.clone(),
                committed,
                prefix_fingerprint: prefix_fingerprint.to_string(),
                complete: false,
                batch_size: 1,
                updated_at: 0,
            })
            .expect("save");

        let stats = sync_scan_resumable(&store, &root, &entries, 1).expect(label);

        assert_eq!(stats.resumed_from, 0, "{label}");
        assert_eq!(stats.upserts, 2, "{label}");
    }
}

#[test]
fn resumable_scan_restarts_on_a_legacy_malformed_cursor() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");
    write(root.join("b.rs"), "b");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");

    let root_key = fingerprint_key(&root.to_string_lossy());
    store
        .connection()
        .execute(
            "INSERT INTO checkpoint(root, cursor, updated_at) VALUES (?1, ?2, 0)",
            params![root_key, "not-a-cursor"],
        )
        .expect("insert legacy checkpoint");

    let stored = store
        .get_checkpoint(&root_key)
        .expect("get")
        .expect("present");
    assert_eq!(stored.committed, 0);
    assert_eq!(stored.prefix_fingerprint, "");

    let stats = sync_scan_resumable(&store, &root, &entries, 1).expect("restart");

    assert_eq!(stats.resumed_from, 0);
    assert_eq!(stats.upserts, 2);
}

#[test]
fn resumable_scan_rejects_a_zero_batch_size() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    let entries = scan_options(&options).expect("scan");

    let error = sync_scan_resumable(&store, &root, &entries, 0).expect_err("zero batch");
    assert!(matches!(error, rusqlite::Error::InvalidParameterName(_)));
}

#[test]
fn resumable_scan_removes_deleted_files() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("files");
    fs::create_dir(&root).expect("mkdir");
    write(root.join("a.txt"), "a");
    write(root.join("b.rs"), "b");
    write(root.join("c.md"), "c");

    let options = ScanOptions::new(root.clone(), 5, 100);
    let store = open(&dir.path().join("index.db")).expect("open");
    sync_scan_resumable(&store, &root, &scan_options(&options).expect("scan"), 2).expect("first");

    fs::remove_file(root.join("b.rs")).expect("remove");
    let stats = sync_scan_resumable(&store, &root, &scan_options(&options).expect("scan"), 2)
        .expect("second");

    assert_eq!(stats.resumed_from, 0);
    assert_eq!(stats.upserts, 0);
    assert_eq!(stats.unchanged, 2);
    assert_eq!(stats.removals, 1);
}
