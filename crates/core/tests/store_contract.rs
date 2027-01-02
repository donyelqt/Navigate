//! Integration tests for the public store contract.

use navigate_core::store::{open, Checkpoint, FileRecord, Store};
use tempfile::TempDir;

fn open_temp() -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("index.db");
    let store = open(&path).expect("open store");
    (dir, store)
}

#[test]
fn open_creates_the_v3_schema_with_wal_and_fts5() {
    let (_dir, store) = open_temp();
    let conn = store.connection();

    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("read user_version");
    assert_eq!(version, 3);

    for table in ["files", "texts", "files_fts", "checkpoint", "settings"] {
        let exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("check table");
        assert_eq!(exists, 1, "{table} missing");
    }

    let checkpoint_columns: Vec<String> = conn
        .prepare("PRAGMA table_info(checkpoint)")
        .expect("prepare checkpoint pragma")
        .query_map([], |row| row.get::<_, String>(1))
        .expect("read checkpoint columns")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect checkpoint columns");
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
            checkpoint_columns.iter().any(|name| name == column),
            "missing checkpoint column {column}"
        );
    }

    let journal_mode: String = conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .expect("read journal mode");
    assert_eq!(journal_mode, "wal");

    conn.execute(
        "INSERT INTO files_fts(path, name, content) VALUES ('a.txt', 'a', 'hello navigate')",
        [],
    )
    .expect("insert into fts");
    let hits: i64 = conn
        .query_row(
            "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'navigate'",
            [],
            |row| row.get(0),
        )
        .expect("query fts");
    assert_eq!(hits, 1);
}

#[test]
fn open_is_idempotent_and_preserves_rows() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("index.db");

    {
        let store = open(&path).expect("first open");
        store
            .connection()
            .execute(
                "INSERT INTO files(path, name, size_bytes, mtime_ns, kind, indexed_at) \
                     VALUES ('a.txt', 'a.txt', 1, 2, 'file', 3)",
                [],
            )
            .expect("insert file");
    }

    let store = open(&path).expect("second open");
    let version: i32 = store
        .connection()
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("read user_version");
    assert_eq!(version, 3);

    let rows: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
        .expect("count files");
    assert_eq!(rows, 1);
}

fn record(path: &str, content: Option<&str>) -> FileRecord {
    let path = std::path::Path::new(path);
    FileRecord {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .into_owned(),
        ext: path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned()),
        size_bytes: content.map(|body| body.len() as u64).unwrap_or(1),
        mtime_ns: 1_700_000_000_000_000_000,
        kind: "file".into(),
        content_indexed: content.is_some(),
        extract_version: 1,
        status: "indexed".into(),
        content: content.map(str::to_owned),
    }
}

fn scalar<T: rusqlite::types::FromSql>(
    store: &Store,
    sql: &str,
    params: &[&dyn rusqlite::types::ToSql],
) -> T {
    store
        .connection()
        .query_row(sql, params, |row| row.get(0))
        .expect("read scalar")
}

#[test]
fn upsert_inserts_metadata_text_and_fts_row() {
    let (_dir, store) = open_temp();
    store
        .upsert_file(&record("a.txt", Some("hello navigate")))
        .expect("insert file");

    let files: i64 = scalar(
        &store,
        "SELECT count(*) FROM files WHERE path = 'a.txt'",
        &[],
    );
    assert_eq!(files, 1);

    let text: String = scalar(
        &store,
        "SELECT content FROM texts WHERE path = 'a.txt'",
        &[],
    );
    assert_eq!(text, "hello navigate");

    let hits: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'navigate'",
        &[],
    );
    assert_eq!(hits, 1);
}

#[test]
fn upsert_with_the_same_record_is_idempotent() {
    let (_dir, store) = open_temp();
    let file = record("a.txt", Some("hello navigate"));

    store.upsert_file(&file).expect("first insert");
    store
        .connection()
        .execute("UPDATE files SET indexed_at = 1 WHERE path = 'a.txt'", [])
        .expect("force old timestamp");

    store.upsert_file(&file).expect("second insert");
    let indexed_at: i64 = scalar(
        &store,
        "SELECT indexed_at FROM files WHERE path = 'a.txt'",
        &[],
    );
    assert_eq!(indexed_at, 1);

    let rows: i64 = scalar(&store, "SELECT count(*) FROM files", &[]);
    assert_eq!(rows, 1);
}

#[test]
fn upsert_advances_indexed_at_when_metadata_changes() {
    let (_dir, store) = open_temp();
    let file = record("a.txt", Some("hello"));
    store.upsert_file(&file).expect("first insert");
    store
        .connection()
        .execute("UPDATE files SET indexed_at = 1 WHERE path = 'a.txt'", [])
        .expect("force old timestamp");

    let mut changed = file.clone();
    changed.size_bytes = file.size_bytes + 1;
    store.upsert_file(&changed).expect("metadata update");

    let indexed_at: i64 = scalar(
        &store,
        "SELECT indexed_at FROM files WHERE path = 'a.txt'",
        &[],
    );
    assert!(indexed_at > 1);
}

#[test]
fn upsert_updates_text_when_only_content_changes() {
    let (_dir, store) = open_temp();
    let mut file = record("a.txt", Some("alpha stale"));
    let size = file.size_bytes;
    let mtime = file.mtime_ns;
    store.upsert_file(&file).expect("first insert");

    file.content = Some("beta fresh".to_owned());
    file.size_bytes = size;
    file.mtime_ns = mtime;
    store.upsert_file(&file).expect("content-only update");

    let text: String = scalar(
        &store,
        "SELECT content FROM texts WHERE path = 'a.txt'",
        &[],
    );
    assert_eq!(text, "beta fresh");

    let stale: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'stale'",
        &[],
    );
    assert_eq!(stale, 0);

    let fresh: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'fresh'",
        &[],
    );
    assert_eq!(fresh, 1);
}

#[test]
fn remove_file_deletes_metadata_text_and_fts_row_and_is_idempotent() {
    let (_dir, store) = open_temp();
    store
        .upsert_file(&record("a.txt", Some("hello navigate")))
        .expect("insert");

    store.remove_file("a.txt").expect("remove");
    let files: i64 = scalar(&store, "SELECT count(*) FROM files", &[]);
    let texts: i64 = scalar(&store, "SELECT count(*) FROM texts", &[]);
    let fts: i64 = scalar(&store, "SELECT count(*) FROM files_fts", &[]);
    assert_eq!((files, texts, fts), (0, 0, 0));

    store.remove_file("a.txt").expect("second remove");
    let files: i64 = scalar(&store, "SELECT count(*) FROM files", &[]);
    assert_eq!(files, 0);
}

#[test]
fn upsert_without_text_indexes_name_and_path_only() {
    let (_dir, store) = open_temp();
    store
        .upsert_file(&record("notes/plain.txt", None))
        .expect("insert");

    let texts: i64 = scalar(&store, "SELECT count(*) FROM texts", &[]);
    assert_eq!(texts, 0);

    let hits: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'plain'",
        &[],
    );
    assert_eq!(hits, 1);
}

#[test]
fn upsert_without_text_drops_the_previous_text() {
    let (_dir, store) = open_temp();
    store
        .upsert_file(&record("a.txt", Some("alpha stale")))
        .expect("first insert");
    store
        .upsert_file(&record("a.txt", None))
        .expect("second insert without text");

    let texts: i64 = scalar(&store, "SELECT count(*) FROM texts", &[]);
    assert_eq!(texts, 0);

    let stale: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'stale'",
        &[],
    );
    assert_eq!(stale, 0);
}

#[test]
fn textless_upsert_ignores_supplied_content() {
    let (_dir, store) = open_temp();
    let mut file = record("a.txt", Some("secret lever"));
    file.content_indexed = false;

    store.upsert_file(&file).expect("insert");

    let texts: i64 = scalar(&store, "SELECT count(*) FROM texts", &[]);
    assert_eq!(texts, 0);

    let lever_hits: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'lever'",
        &[],
    );
    assert_eq!(lever_hits, 0);

    let secret_hits: i64 = scalar(
        &store,
        "SELECT count(*) FROM files_fts WHERE files_fts MATCH 'secret'",
        &[],
    );
    assert_eq!(secret_hits, 0);
}

#[test]
fn checkpoint_roundtrips_and_is_clearable() {
    let (_dir, store) = open_temp();

    assert!(store.get_checkpoint("root").expect("get missing").is_none());

    store
        .save_checkpoint(&checkpoint("root", 2, "abcd", false, 2))
        .expect("save");
    let stored = store.get_checkpoint("root").expect("get").expect("present");
    assert_eq!(stored.root, "root");
    assert_eq!(stored.committed, 2);
    assert_eq!(stored.prefix_fingerprint, "abcd");
    assert!(!stored.complete);
    assert_eq!(stored.batch_size, 2);
    assert!(stored.updated_at > 0);
    assert_eq!(legacy_cursor(&store, "root"), "2\u{1f}abcd");

    store
        .save_checkpoint(&checkpoint("root", 3, "beef", true, 4))
        .expect("overwrite");
    let stored = store.get_checkpoint("root").expect("get").expect("present");
    assert_eq!(stored.committed, 3);
    assert_eq!(stored.prefix_fingerprint, "beef");
    assert!(stored.complete);
    assert_eq!(stored.batch_size, 4);
    assert_eq!(legacy_cursor(&store, "root"), "3\u{1f}beef");

    store.clear_checkpoint("root").expect("clear");
    assert!(store
        .get_checkpoint("root")
        .expect("get after clear")
        .is_none());
}

fn legacy_cursor(store: &Store, root: &str) -> String {
    store
        .connection()
        .query_row(
            "SELECT cursor FROM checkpoint WHERE root = ?1",
            [root],
            |row| row.get(0),
        )
        .expect("read legacy cursor")
}

fn checkpoint(
    root: &str,
    committed: usize,
    prefix_fingerprint: &str,
    complete: bool,
    batch_size: usize,
) -> Checkpoint {
    Checkpoint {
        root: root.to_string(),
        committed,
        prefix_fingerprint: prefix_fingerprint.to_string(),
        complete,
        batch_size,
        updated_at: 0,
    }
}

#[test]
fn checkpoint_survives_reopen_and_missing_root_is_not_an_error() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("index.db");
    {
        let store = open(&path).expect("open");
        store
            .save_checkpoint(&checkpoint("root", 1, "00", false, 1))
            .expect("save");
    }

    let store = open(&path).expect("reopen");
    let stored = store.get_checkpoint("root").expect("get").expect("present");
    assert_eq!(stored.committed, 1);
    assert_eq!(stored.prefix_fingerprint, "00");
    assert!(!stored.complete);
    assert_eq!(stored.batch_size, 1);

    store.clear_checkpoint("absent").expect("clear missing");
    assert!(store
        .get_checkpoint("absent")
        .expect("get absent")
        .is_none());
}
