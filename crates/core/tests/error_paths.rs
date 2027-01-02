//! Error-path characterization/contract tests (Task 30a, audit-only).
//!
//! These tests assert the CURRENT behavior of the public APIs. Several tests
//! intentionally pin known-buggy behavior; 30b updates them with the new
//! policy from `docs/adr/0005-task30b-refactor.md`. They are not a declaration
//! that the current behavior is correct.
//!
//! `Store::connection` is used here only for test setup and oracle reads
//! (seeding rows, counting rows, inspecting checkpoints). It is documented
//! test-only and is not a new production API.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use navigate_core::change::{apply_change, Change, ChangeQueue};
use navigate_core::fingerprint::fingerprint_key;
use navigate_core::query::{parse_query, Query, QueryError, QueryPart};
use navigate_core::scan::{
    checkpoint_for, scan_files, scan_options, sync_scan, sync_scan_resumable, FileEntry,
    ScanOptions,
};
use navigate_core::search::search_paged;
use navigate_core::store::{open, FileRecord, Store};
use navigate_core::watch::{reconcile, RootWatcher, Watcher};
use rusqlite::params;
use tempfile::TempDir;

#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn write(path: impl AsRef<Path>, body: &str) -> PathBuf {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture parent");
    }
    fs::write(path, body).expect("write fixture");
    path.to_path_buf()
}

fn record(
    path: &str,
    ext: Option<&str>,
    size_bytes: u64,
    mtime_ns: i64,
    content: Option<&str>,
) -> FileRecord {
    FileRecord {
        path: path.to_string(),
        name: Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        ext: ext.map(|value| value.to_string()),
        size_bytes,
        mtime_ns,
        kind: "file".to_string(),
        content_indexed: content.is_some(),
        extract_version: if content.is_some() { 1 } else { 0 },
        status: "indexed".to_string(),
        content: content.map(str::to_string),
    }
}

fn upsert_all(store: &Store, records: &[FileRecord]) {
    for record in records {
        store.upsert_file(record).expect("upsert fixture record");
    }
}

fn count(store: &Store, table: &str, path: &str) -> i64 {
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE path = ?1");
    let mut statement = store.connection().prepare(&sql).expect("prepare count");
    statement
        .query_row(params![path], |row| row.get(0))
        .expect("count row")
}

fn paths(records: &[FileRecord]) -> Vec<String> {
    records.iter().map(|record| record.path.clone()).collect()
}

fn entry(path: PathBuf, size: u64, mtime_ns: i64) -> FileEntry {
    FileEntry {
        path: PathBuf::from(fingerprint_key(&path.to_string_lossy())),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        ext: path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned()),
        size_bytes: size,
        mtime_ns,
        kind: "text".to_string(),
    }
}

fn setup_root() -> (TempDir, PathBuf, Store) {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("root");
    fs::create_dir_all(&root).expect("create root");
    let store = open(&dir.path().join("index.db")).expect("open store");
    (dir, root, store)
}

fn scan_root(root: &Path) -> Vec<FileEntry> {
    scan_options(&ScanOptions::new(root.to_path_buf(), 5, 100)).expect("scan root")
}

// ---------------------------------------------------------------------------
// F01: metadata-only producers and content loss
// ---------------------------------------------------------------------------

#[test]
fn f01_metadata_sync_purges_text_and_logs_a_content_guard() {
    let (_dir, root, store) = setup_root();
    write(root.join("a.txt"), "UNIQUE-CONTENT-MARKER-30a");

    let entries = scan_root(&root);
    let key = fingerprint_key(&entries[0].path.to_string_lossy());
    store
        .upsert_file(&record(
            &key,
            Some("txt"),
            entries[0].size_bytes,
            entries[0].mtime_ns,
            Some("UNIQUE-CONTENT-MARKER-30a lever"),
        ))
        .expect("seed content");

    assert_eq!(count(&store, "texts", &key), 1);

    // Current sync_scan metadata-only behavior: the content and FTS row are
    // removed and extract_version resets to 0. Capture the guard event from
    // this first purge.
    let logs = capture_logs(|| {
        let stats = sync_scan(&store, &root, &entries).expect("metadata-only sync");
        assert_eq!(stats.upserts, 1);
    });
    assert_eq!(count(&store, "texts", &key), 0);
    let lever_hits: i64 = store
        .connection()
        .query_row(
            "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'lever'",
            [],
            |row| row.get(0),
        )
        .expect("fts hits");
    assert_eq!(lever_hits, 0, "metadata-only sync must purge FTS text");
    let (content_indexed, extract_version): (bool, u32) = store
        .connection()
        .query_row(
            "SELECT content_indexed, extract_version FROM files WHERE path = ?1",
            params![key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("row");
    assert!(!content_indexed);
    assert_eq!(extract_version, 0);

    assert!(logs.contains(r#""phase":"content_guard""#), "logs: {logs}");
    assert_absent(&logs, "UNIQUE-CONTENT-MARKER-30a");
}

// ---------------------------------------------------------------------------
// F02: empty vs depth-truncated prune, max_files abort
// ---------------------------------------------------------------------------

#[test]
fn f02_depth_truncated_entries_prune_while_genuine_empty_root_does_not() {
    let (_dir, root, store) = setup_root();
    write(root.join("top.txt"), "t");
    write(root.join("sub").join("deep.txt"), "d");

    let full = scan_root(&root);
    sync_scan(&store, &root, &full).expect("full sync");
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("top.txt").to_string_lossy())
        ),
        1
    );
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("sub").join("deep.txt").to_string_lossy())
        ),
        1
    );

    // Current behavior: a shallow scan is a complete scan of the shallow
    // scope, so sync prunes the depth-truncated rows. Genuine empty root:
    let empty_root = _dir.path().join("empty");
    fs::create_dir_all(&empty_root).expect("create empty root");
    let empty_stats = sync_scan(&store, &empty_root, &[]).expect("empty sync");
    assert_eq!(empty_stats.removals, 0);

    // Depth-truncated sync prunes the missing nested row (characterization).
    let shallow = scan_options(&ScanOptions::new(root.clone(), 1, 100)).expect("shallow scan");
    let stats = sync_scan(&store, &root, &shallow).expect("shallow sync");
    assert_eq!(stats.removals, 1);
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("sub").join("deep.txt").to_string_lossy())
        ),
        0
    );
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("top.txt").to_string_lossy())
        ),
        1
    );
}

#[test]
fn f02_max_files_abort_leaves_index_untouched_and_logs() {
    let (_dir, root, store) = setup_root();
    write(root.join("a.txt"), "a");
    write(root.join("b.txt"), "b");
    write(root.join("c.txt"), "c");

    let options = ScanOptions::new(root.clone(), 5, 2);
    let error = scan_options(&options).expect_err("max files should error");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert_eq!(
        store
            .connection()
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get::<_, i64>(0))
            .expect("count"),
        0,
        "an aborted scan must not sync partial entries"
    );

    let logs = capture_logs(|| {
        assert!(scan_options(&options).is_err());
    });
    assert!(logs.contains(r#""phase":"max_files""#), "logs: {logs}");
}

// ---------------------------------------------------------------------------
// F03: root scope, key folding, prune boundaries
// ---------------------------------------------------------------------------

#[test]
fn f03_root_slash_prunes_only_children() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[
            record("/a.txt", Some("txt"), 1, 100, None),
            record("/b.txt", Some("txt"), 1, 200, None),
        ],
    );

    // Root "/" uses a "/" prefix, so the scan prunes siblings under the
    // filesystem root but keeps the listed entry.
    let stats = sync_scan(
        &store,
        Path::new("/"),
        &[entry(PathBuf::from("/a.txt"), 1, 100)],
    )
    .expect("sync /");
    assert_eq!(stats.removals, 1);
    assert_eq!(count(&store, "files", "/a.txt"), 1);
    assert_eq!(count(&store, "files", "/b.txt"), 0);
}

#[test]
fn f03_empty_root_key_is_rejected() {
    let (_dir, _root, store) = setup_root();
    upsert_all(&store, &[record("/a.txt", Some("txt"), 1, 100, None)]);

    // An empty root key is invalid input and must not delete absolute rows.
    let err = sync_scan(&store, Path::new(""), &[]).expect_err("sync empty key");
    assert!(matches!(err, rusqlite::Error::InvalidParameterName(_)));
    assert_eq!(count(&store, "files", "/a.txt"), 1);
}

#[test]
fn f03_case_unc_trailing_slash_root_stays_scoped() {
    let (_dir, _root, store) = setup_root();
    let root_upper = _dir.path().join("Root").join("Sub");
    fs::create_dir_all(&root_upper).expect("create root");
    write(root_upper.join("a.txt"), "a");
    let sibling = _dir.path().join("Root").join("Sub2");
    write(sibling.join("keep.txt"), "keep");

    sync_scan(&store, &root_upper, &scan_root(&root_upper)).expect("first sync");
    sync_scan(&store, &sibling, &scan_root(&sibling)).expect("sibling sync");
    // Same root in a different case/traversal form with a trailing slash; the
    // key must still be the same and must not touch the sibling.
    let key = fingerprint_key(&root_upper.to_string_lossy());
    let alternate = format!("{key}/");
    assert_eq!(fingerprint_key(&alternate), key);
    let stats = sync_scan(&store, Path::new(&alternate), &scan_root(&root_upper))
        .expect("rescan alternate form");
    assert_eq!(stats.removals, 0);
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root_upper.join("a.txt").to_string_lossy())
        ),
        1
    );
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&sibling.join("keep.txt").to_string_lossy())
        ),
        1
    );
}

#[test]
fn f03_prefix_sibling_is_not_pruned_by_root_rescan() {
    let (_dir, root, store) = setup_root();
    write(root.join("a.txt"), "a");
    let sibling = _dir.path().join("root2");
    write(sibling.join("b.txt"), "b");

    sync_scan(&store, &root, &scan_root(&root)).expect("sync root");
    sync_scan(&store, &sibling, &scan_root(&sibling)).expect("sync sibling");

    let stats = sync_scan(&store, &root, &[]).expect("rescan root empty");
    assert_eq!(stats.removals, 1);
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("a.txt").to_string_lossy())
        ),
        0
    );
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&sibling.join("b.txt").to_string_lossy())
        ),
        1
    );
}

#[test]
fn f03_removed_then_created_converges() {
    let (_dir, root, store) = setup_root();
    let path = root.join("a.txt");
    write(&path, "one");
    let change = Change::Created(path.clone());
    apply_change(&store, &change).expect("apply create");
    assert_eq!(
        count(&store, "files", &fingerprint_key(&path.to_string_lossy())),
        1
    );

    apply_change(&store, &Change::Removed(path.clone())).expect("apply remove");
    assert_eq!(
        count(&store, "files", &fingerprint_key(&path.to_string_lossy())),
        0
    );

    write(&path, "two");
    apply_change(&store, &Change::Created(path.clone())).expect("re-create");
    assert_eq!(
        count(&store, "files", &fingerprint_key(&path.to_string_lossy())),
        1
    );
}

// ---------------------------------------------------------------------------
// F04: reconcile/queue/root scope/sweep ordering
// ---------------------------------------------------------------------------

#[test]
fn f04_duplicate_pending_changes_and_replay_converge() {
    let (_dir, root, store) = setup_root();
    let path = root.join("a.txt");
    write(&path, "hello");
    let mut watcher = RootWatcher::new(root.clone());
    let pending = vec![Change::Created(path.clone()), Change::Created(path.clone())];
    let stats =
        reconcile(&store, std::slice::from_ref(&root), pending, &mut watcher).expect("reconcile");
    assert_eq!(stats[0].entries, 1);
    assert_eq!(
        count(&store, "files", &fingerprint_key(&path.to_string_lossy())),
        1
    );
}

#[test]
fn f04_pending_change_outside_root_is_applied_and_kept() {
    let (_dir, root, store) = setup_root();
    let outside = _dir.path().join("outside");
    write(outside.join("b.txt"), "b");
    let mut watcher = RootWatcher::new(root.clone());
    // Current behavior: apply_change is not root-scoped; sweep only knows the
    // supplied roots. Characterized; 30b needs root scoping/policy.
    reconcile(
        &store,
        std::slice::from_ref(&root),
        vec![Change::Created(outside.join("b.txt"))],
        &mut watcher,
    )
    .expect("reconcile");
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&outside.join("b.txt").to_string_lossy())
        ),
        1
    );
}

struct ThrowingWatcher;

impl Watcher for ThrowingWatcher {
    fn feed(&mut self, _changes: Vec<Change>) -> Vec<Change> {
        panic!("watcher failed");
    }
}

#[test]
fn f04_watcher_panic_with_pending_change_still_applies_and_sweeps() {
    let (_dir, root, store) = setup_root();
    let path = root.join("a.txt");
    write(&path, "hello");
    let mut watcher = ThrowingWatcher;
    let stats = reconcile(
        &store,
        std::slice::from_ref(&root),
        vec![Change::Created(path.clone())],
        &mut watcher,
    )
    .expect("reconcile degrades to sweep-only");
    assert_eq!(stats.len(), 1);
    assert_eq!(
        count(&store, "files", &fingerprint_key(&path.to_string_lossy())),
        1
    );
}

#[test]
fn f04_sweep_first_root_error_stops_later_roots() {
    let (_dir, root, store) = setup_root();
    let missing = _dir.path().join("missing");
    let existing = root.join("b.txt");
    write(&existing, "b");

    navigate_core::sweep::sweep(&store, &[missing, root.clone()])
        .expect_err("missing root should abort the sweep");
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&existing.to_string_lossy())
        ),
        0,
        "a later root must not be committed after an earlier root error"
    );
}

#[test]
fn f04_queue_zero_capacity_rejects_everything() {
    let mut queue = ChangeQueue::new(0);
    assert!(!queue.push(Change::Created(PathBuf::from("/a"))));
    assert!(queue.is_empty());
    assert!(queue.drain().is_empty());
}

// ---------------------------------------------------------------------------
// F05: resumable cursors/stats/limits/empty prune
// ---------------------------------------------------------------------------

#[test]
fn f05_resumable_33k_paths_survives_chunked_lookups() {
    let (_dir, root, store) = setup_root();
    let mut entries = Vec::with_capacity(33_000);
    for index in 0..33_000usize {
        let path = root.join(format!("bulk/f{index:05}.txt"));
        entries.push(entry(path, index as u64, index as i64));
    }

    // Seed the rows in one transaction (test-only setup through the public
    // connection) so the resume call reaches the bulk lookup.
    {
        let tx = store.connection().unchecked_transaction().expect("tx");
        let mut statement = tx
            .prepare(
                "INSERT INTO files(path, name, ext, size_bytes, mtime_ns, kind, \
                 content_indexed, extract_version, status, indexed_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 0, 'indexed', 0)",
            )
            .expect("prepare bulk insert");
        for item in &entries {
            statement
                .execute(params![
                    item.path.to_string_lossy().to_string(),
                    item.name,
                    item.ext,
                    item.size_bytes as i64,
                    item.mtime_ns,
                    item.kind,
                ])
                .expect("bulk insert");
        }
        drop(statement);
        tx.commit().expect("commit seed");
    }

    let root_key = fingerprint_key(&root.to_string_lossy());
    store
        .save_checkpoint(&checkpoint_for(&root_key, &entries, 32_999, 100))
        .expect("save checkpoint");

    // indexed_at_map must chunk the IN lists instead of one 33k-variable
    // statement, which exceeds SQLite's variable limit. Resuming one entry
    // before the end keeps this test about the bulk lookups, not 33k per-row
    // commits, while the suffix stats prove the seeded rows survived.
    let stats = sync_scan_resumable(&store, &root, &entries, 100).expect("resumable scan");
    assert_eq!(stats.resumed_from, 32_999);
    assert_eq!(stats.entries, 33_000);
    assert_eq!(stats.upserts, 0);
    assert_eq!(stats.unchanged, 1);
    assert_eq!(stats.removals, 0);
}

#[test]
fn f05_resumable_stats_cover_only_the_resumed_suffix() {
    let (_dir, root, store) = setup_root();
    write(root.join("a.txt"), "a");
    write(root.join("b.txt"), "b");
    write(root.join("c.txt"), "c");
    write(root.join("d.txt"), "d");

    let original = scan_root(&root);
    sync_scan_resumable(&store, &root, &original, 2).expect("cold resumable");

    // Checkpoint a valid prefix of two entries; then change only the suffix.
    let root_key = fingerprint_key(&root.to_string_lossy());
    store
        .save_checkpoint(&checkpoint_for(&root_key, &original, 2, 2))
        .expect("save checkpoint");

    let mut changed = original.clone();
    changed[3].size_bytes += 1;
    changed[3].mtime_ns += 1_000;

    let stats = sync_scan_resumable(&store, &root, &changed, 3).expect("resume");
    assert_eq!(stats.resumed_from, 2);
    assert_eq!(stats.entries, 4);
    // Current behavior: totals cover entries[start..] only, so the two
    // already-resumed entries are not in upserts/unchanged.
    assert_eq!(stats.upserts, 1);
    assert_eq!(stats.unchanged, 1);
}

#[test]
fn f05_checkpoint_table_has_structured_columns() {
    let (_dir, _root, store) = setup_root();
    let mut statement = store
        .connection()
        .prepare("PRAGMA table_info(checkpoint)")
        .expect("prepare pragma");
    let columns: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(1))
        .expect("columns")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect columns");
    for column in [
        "root",
        "cursor",
        "committed",
        "prefix_fingerprint",
        "complete",
        "batch_size",
        "updated_at",
    ] {
        assert!(
            columns.iter().any(|name| name == column),
            "missing {column}"
        );
    }
}

#[test]
fn f05_empty_resumable_scan_prunes_the_root_currently() {
    let (_dir, root, store) = setup_root();
    write(root.join("a.txt"), "a");
    sync_scan_resumable(&store, &root, &scan_root(&root), 2).expect("seed");

    let stats = sync_scan_resumable(&store, &root, &[], 2).expect("empty resume");
    assert_eq!(stats.resumed_from, 0);
    assert_eq!(stats.removals, 1);
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("a.txt").to_string_lossy())
        ),
        0
    );
}

#[test]
fn f05_resumable_zero_batch_is_invalid() {
    let (_dir, root, store) = setup_root();
    write(root.join("a.txt"), "a");
    let error = sync_scan_resumable(&store, &root, &scan_root(&root), 0)
        .expect_err("zero batch should error");
    assert!(matches!(error, rusqlite::Error::InvalidParameterName(_)));
}

// ---------------------------------------------------------------------------
// F06: parser/overflow/type/quote/NUL characterization
// ---------------------------------------------------------------------------

#[test]
fn f06_bare_date_is_a_term_not_a_date_filter() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[record(
            "/data/other.txt",
            Some("txt"),
            10,
            1_700_000_000_000_000_000,
            Some("nothing"),
        )],
    );

    let bare = parse_query("2026-01-01").expect("parse bare date");
    assert_eq!(bare.parts, vec![QueryPart::Term("2026-01-01".to_string())]);
    let filtered = parse_query("date:<2026-06-01").expect("parse date filter");
    assert!(matches!(filtered.parts[0], QueryPart::Date(_)));

    let bare_results = navigate_core::search::search(&bare, &store).expect("bare search");
    assert!(
        bare_results.records.is_empty(),
        "bare date must not act as a filter"
    );

    let filtered_results =
        navigate_core::search::search(&filtered, &store).expect("filtered search");
    assert_eq!(paths(&filtered_results.records), vec!["/data/other.txt"]);
}

#[test]
fn f06_overflow_filters_are_rejected_not_skipped() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[
            record(
                "/data/small.txt",
                Some("txt"),
                10,
                1_000_000_000_000_000_000,
                None,
            ),
            record(
                "/data/large.txt",
                Some("txt"),
                10_000_000,
                2_000_000_000_000_000_000,
                None,
            ),
        ],
    );

    // Regression for the fuzz-founded debug overflow: these specs are outside
    // the i64 nanosecond/byte range and must be rejected, not skipped.
    let size = parse_query("size:>9223372036854775807gb").expect_err("size overflow");
    assert!(matches!(size, QueryError::InvalidSizeFilter));
    let date = parse_query("date:>9999-12-31").expect_err("date overflow");
    assert!(matches!(date, QueryError::InvalidDateFilter));

    // A query built without parsing must fail at the store boundary too, so a
    // raw QueryPart can never silently skip a predicate.
    let direct = Query {
        parts: vec![QueryPart::Size(">9223372036854775807gb".to_string())],
    };
    assert!(store.query_files(&direct).is_err());
}

#[test]
fn f06_type_filters_are_case_sensitive_and_use_the_last_extension() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[
            record("/data/a.txt", Some("txt"), 1, 100, None),
            record("/data/b.tar.gz", Some("gz"), 2, 200, None),
        ],
    );

    assert!(paths(
        &navigate_core::search::search(&parse_query("type:TXT").expect("parse"), &store)
            .expect("search")
            .records
    )
    .is_empty());
    assert_eq!(
        paths(
            &navigate_core::search::search(&parse_query("type:txt").expect("parse"), &store)
                .expect("search")
                .records
        ),
        vec!["/data/a.txt"]
    );
    assert!(
        paths(
            &navigate_core::search::search(&parse_query("type:tar.gz").expect("parse"), &store)
                .expect("search")
                .records
        )
        .is_empty(),
        "the indexed extension is gz, not tar.gz"
    );
}

#[test]
fn f06_empty_phrase_and_backslash_terms_are_rejected_not_panicked() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[record("/data/a.txt", Some("txt"), 1, 100, Some("alpha"))],
    );

    let empty = parse_query("\"\"").expect("parse empty phrase");
    assert_eq!(empty.parts, vec![QueryPart::Phrase(String::new())]);
    let error = match navigate_core::search::search(&empty, &store) {
        Ok(_) => panic!("empty phrase should reject"),
        Err(err) => err,
    };
    assert!(matches!(error, rusqlite::Error::InvalidParameterName(_)));

    let backslash = parse_query("\"a\\b\"").expect("parse quoted backslash");
    assert!(matches!(&backslash.parts[0], QueryPart::Phrase(value) if value == "a\\b"));
    assert!(navigate_core::search::search(&backslash, &store).is_err());

    let unquoted = parse_query("a\\b").expect("parse unquoted backslash");
    assert!(matches!(&unquoted.parts[0], QueryPart::Term(value) if value == "a\\b"));
    assert!(navigate_core::search::search(&unquoted, &store).is_err());
}

#[test]
fn f06_nul_in_query_is_rejected_before_fts() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[record("/data/a.txt", Some("txt"), 1, 100, Some("alpha"))],
    );

    // 30b: control characters never reach the FTS5 expression. The parser
    // rejects them with a typed error instead of surfacing an FTS5 syntax
    // error from the match builder.
    let term = parse_query("a\0b").expect_err("NUL term rejected");
    assert!(matches!(term, QueryError::InvalidTerm));
    let quoted = parse_query("\"a\0b\"").expect_err("NUL phrase rejected");
    assert!(matches!(quoted, QueryError::InvalidTerm));
    assert_eq!(
        navigate_core::search::search(&parse_query("alpha").unwrap(), &store)
            .unwrap()
            .records
            .len(),
        1
    );
}

// ---------------------------------------------------------------------------
// F07: content loading, pagination bounds, migration/locked/concurrency
// ---------------------------------------------------------------------------

#[test]
fn f07_filter_and_page_results_load_content_unbounded() {
    let (_dir, _root, store) = setup_root();
    let large = "x".repeat(2 * 1024 * 1024);
    upsert_all(
        &store,
        &[
            record(
                "/data/big.txt",
                Some("txt"),
                large.len() as u64,
                100,
                Some(&large),
            ),
            record("/data/other.txt", Some("txt"), 2, 200, Some("small")),
        ],
    );

    let filter_only = parse_query("type:txt").expect("parse filter");
    let listed = store.query_files(&filter_only).expect("query_files");
    assert_eq!(listed.len(), 2);
    assert_eq!(
        listed[0].content.as_deref().map(str::len),
        Some(2 * 1024 * 1024)
    );

    let page =
        search_paged(&parse_query("big").expect("parse big"), &store, 1, 0).expect("search_paged");
    assert_eq!(page.records.len(), 1);
    assert_eq!(
        page.records[0].content.as_deref().map(str::len),
        Some(2 * 1024 * 1024)
    );
}

#[test]
fn f07_query_newest_clamps_huge_limit() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[
            record("/data/1.txt", Some("txt"), 1, 1, None),
            record("/data/2.txt", Some("txt"), 1, 2, None),
            record("/data/3.txt", Some("txt"), 1, 3, None),
        ],
    );

    // `usize::MAX` is clamped instead of cast to i64 -1 (SQLite no-limit).
    let newest = store.query_newest(usize::MAX).expect("query_newest max");
    assert_eq!(newest.len(), 3);
}

#[test]
fn f07_typo_fallback_applies_filters() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[
            record("/data/zzz.pdf", Some("pdf"), 100, 100, None),
            record("/data/abe", Some("exe"), 5, 300, None),
            record("/data/ab", None, 5, 200, None),
        ],
    );

    let query = parse_query("type:exe ab").expect("parse");
    let result = navigate_core::search::search(&query, &store).expect("search");
    assert_eq!(paths(&result.records), vec!["/data/abe"]);
    assert_eq!(result.records[0].ext.as_deref(), Some("exe"));
}

#[test]
fn f07_search_paged_pages_do_not_overlap_and_past_end_is_empty() {
    let (_dir, _root, store) = setup_root();
    let records: Vec<FileRecord> = (0..10)
        .map(|index| {
            record(
                &format!("/data/f{index:02}.txt"),
                Some("txt"),
                index,
                index as i64,
                None,
            )
        })
        .collect();
    upsert_all(&store, &records);

    let query = parse_query("type:txt").expect("parse");
    let mut seen = Vec::new();
    for offset in [0, 3, 6, 9] {
        let page = search_paged(&query, &store, 3, offset).expect("page");
        assert!(page.records.len() <= 3);
        assert!(
            page.records
                .iter()
                .all(|record| !seen.contains(&record.path)),
            "page at offset {offset} overlaps a previous page"
        );
        seen.extend(paths(&page.records));
    }
    let past_end = search_paged(&query, &store, 3, 30).expect("past end");
    assert!(past_end.records.is_empty());
    assert!(!past_end.has_more);
}

#[test]
fn f07_locked_write_is_busy_without_retry() {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("index.db");
    let store = open(&db).expect("open store");
    upsert_all(&store, &[record("/data/a.txt", Some("txt"), 1, 100, None)]);

    let blocker = rusqlite::Connection::open(&db).expect("open blocker");
    let transaction = blocker.unchecked_transaction().expect("blocker tx");
    transaction
        .execute(
            "INSERT INTO files(path, name, ext, size_bytes, mtime_ns, kind, \
             content_indexed, extract_version, status, indexed_at) \
             VALUES ('/data/blocked.txt', 'blocked.txt', 'txt', 1, 200, 'text', 0, 0, 'indexed', 0)",
            params![],
        )
        .expect("blocker insert");

    let error = store
        .upsert_file(&record("/data/b.txt", Some("txt"), 1, 300, None))
        .expect_err("writer should be blocked");
    let message = error.to_string().to_lowercase();
    assert!(
        message.contains("busy") || message.contains("locked"),
        "unexpected error: {error}"
    );

    drop(transaction);
    drop(blocker);
}

#[test]
fn f07_newer_schema_version_is_rejected() {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("index.db");
    {
        let store = open(&db).expect("open store");
        store
            .connection()
            .execute_batch("DROP TABLE files;")
            .expect("drop files");
        store
            .connection()
            .pragma_update(None, "user_version", 4)
            .expect("set newer version");
    }

    // A newer schema is not opened or migrated. It must fail with a clear
    // error and leave the database version untouched.
    let err = match open(&db) {
        Ok(_) => panic!("newer schema was accepted"),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("newer than this build"),
        "unexpected error: {err}"
    );

    let version: i32 = rusqlite::Connection::open(&db)
        .expect("raw open")
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("version");
    assert_eq!(version, 4);
}

#[test]
fn f07_corrupt_legacy_schema_fails_open() {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("index.db");
    {
        let conn = rusqlite::Connection::open(&db).expect("open raw");
        conn.pragma_update(None, "user_version", 1)
            .expect("set version");
        // A view with the indexed table name makes the migration's CREATE
        // TABLE fail rather than silently reusing an incompatible schema.
        conn.execute("CREATE VIEW files(path) AS SELECT 1", [])
            .expect("conflicting view");
    }
    assert!(
        open(&db).is_err(),
        "incompatible legacy schema must not open"
    );
}

#[test]
fn f07_search_during_index_does_not_error() {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("index.db");
    let writer_store = open(&db).expect("writer store");
    let reader_store = open(&db).expect("reader store");
    let stop = Arc::new(AtomicBool::new(false));
    let errors = Arc::new(std::sync::Mutex::new(Vec::new()));

    let reader_stop = stop.clone();
    let reader_errors = errors.clone();
    let reader = std::thread::spawn(move || {
        let query = parse_query("needle").expect("parse");
        while !reader_stop.load(Ordering::Relaxed) {
            if let Err(err) = navigate_core::search::search(&query, &reader_store) {
                reader_errors.lock().expect("errors").push(err.to_string());
            }
        }
    });

    for index in 0..200u32 {
        writer_store
            .upsert_file(&record(
                &format!("/data/needle{index:03}.txt"),
                Some("txt"),
                index as u64,
                index as i64,
                Some("needle"),
            ))
            .expect("writer upsert");
    }

    stop.store(true, Ordering::Relaxed);
    reader.join().expect("reader join");
    let errors = errors.lock().expect("errors");
    assert!(errors.is_empty(), "reader saw errors: {errors:?}");
    assert_eq!(
        writer_store
            .connection()
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get::<_, i64>(0))
            .expect("count"),
        200
    );
}

// ---------------------------------------------------------------------------
// F09: defaults, scan/sweep bounds, symlinks, non-UTF8, IPC shape
// ---------------------------------------------------------------------------

#[test]
fn f09_scan_depth_zero_is_empty_and_scan_files_is_unbounded() {
    let (_dir, root, store) = setup_root();
    write(root.join("top.txt"), "t");
    fs::create_dir(root.join("sub")).expect("mkdir");
    write(root.join("sub").join("deep.txt"), "d");

    assert!(scan_files(&root, 0).expect("depth 0").is_empty());
    assert_eq!(scan_files(&root, 1).expect("depth 1").len(), 1);
    assert_eq!(scan_files(&root, usize::MAX).expect("unlimited").len(), 2);
    assert_eq!(
        store
            .connection()
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get::<_, i64>(0))
            .expect("count"),
        0
    );
}

#[test]
fn f09_sweep_has_no_exclusions_and_indexes_everything() {
    let (_dir, root, store) = setup_root();
    write(root.join("keep.txt"), "k");
    write(root.join("skip.txt"), "s");
    fs::create_dir(root.join("skip-dir")).expect("mkdir");
    write(root.join("skip-dir").join("x.txt"), "x");

    let mut options = ScanOptions::new(root.clone(), 5, 100);
    options.exclude(root.join("skip.txt"));
    options.exclude(root.join("skip-dir"));
    let scanned = scan_options(&options).expect("scanned");
    let scanned_paths: Vec<String> = scanned
        .into_iter()
        .map(|item| item.path.to_string_lossy().into_owned())
        .collect();
    assert!(!scanned_paths.iter().any(|path| path.contains("skip")));

    // Current behavior: sweep has no exclusion parameter, so it indexes the
    // same files a scan with exclusions would drop. Characterized; 30b.
    let reports = navigate_core::sweep::sweep(&store, std::slice::from_ref(&root)).expect("sweep");
    assert_eq!(reports[0].entries, 3);
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&root.join("skip.txt").to_string_lossy())
        ),
        1
    );
}

#[cfg(unix)]
#[test]
fn f09_symlinked_directory_is_not_followed() {
    let (_dir, root, store) = setup_root();
    write(root.join("real.txt"), "r");
    let outside = _dir.path().join("outside");
    write(&outside.join("secret.txt"), "s");
    std::os::unix::fs::symlink(&outside, root.join("link")).expect("symlink dir");

    let found = scan_root(&root);
    assert_eq!(found.len(), 1);
    assert!(found[0].path.ends_with("real.txt"));
    assert_eq!(
        count(
            &store,
            "files",
            &fingerprint_key(&outside.join("secret.txt").to_string_lossy())
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn f09_non_utf8_filenames_are_lossy_in_the_key() {
    let (_dir, root, store) = setup_root();
    let invalid = std::ffi::OsStr::from_bytes(b"bad_\xff_name.txt");
    fs::write(root.join(invalid), "x").expect("write non-utf8 file");

    let entries = scan_root(&root);
    let lossy = entries
        .iter()
        .find(|item| item.path.to_string_lossy().contains('\u{fffd}'))
        .expect("lossy entry");
    assert_eq!(
        lossy.path.to_string_lossy(),
        fingerprint_key(&lossy.path.to_string_lossy())
    );
    assert_eq!(
        count(&store, "files", &lossy.path.to_string_lossy()),
        1,
        "sync uses the lossy canonical key"
    );
}

#[test]
fn f09_core_query_all_and_unknown_folder_filter_is_empty() {
    let (_dir, _root, store) = setup_root();
    upsert_all(
        &store,
        &[
            record("/data/a.txt", Some("txt"), 1, 100, None),
            record("/data/b.bin", None, 2, 200, None),
        ],
    );
    let all = store
        .query_files(&parse_query("").expect("empty parse"))
        .expect("all");
    assert_eq!(all.len(), 2);
    let folders = store
        .query_files(&parse_query("type:folder").expect("folder parse"))
        .expect("folders");
    assert!(
        folders.is_empty(),
        "core has no folder rows; organizer maps folder to empty"
    );
}

fn assert_absent(logs: &str, marker: &str) {
    assert!(
        !logs.contains(marker),
        "marker {marker:?} leaked into log: {logs}"
    );
}

/// Capture redacted log lines for one test. Serialized because the sink is
/// process-global.
fn capture_logs<F: FnOnce()>(f: F) -> String {
    use std::io::{self, Write};
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("sink lock").extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let _guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let sink = Arc::new(Mutex::new(Vec::new()));
    navigate_core::logging::set_capture_sink(Box::new(Sink(sink.clone())));
    f();
    navigate_core::logging::clear_capture_sink();
    let bytes = sink.lock().expect("sink bytes").clone();
    String::from_utf8(bytes).expect("utf8 logs")
}
