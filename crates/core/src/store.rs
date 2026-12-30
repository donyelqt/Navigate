//! SQLite store for the index.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

pub const SCHEMA_VERSION: i32 = 1;

/// One file's metadata plus the extracted text that is indexed for it.
///
/// `content_indexed` must agree with `content`: when it is true, the content
/// is stored in `texts` and searched by FTS5; when it is false, both are
/// removed. The store is idempotent: upserting an identical record leaves
/// `indexed_at` untouched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRecord {
    pub path: String,
    pub name: String,
    pub ext: Option<String>,
    pub size_bytes: u64,
    pub mtime_ns: i64,
    pub kind: String,
    pub content_indexed: bool,
    pub extract_version: u32,
    pub status: String,
    pub content: Option<String>,
}

struct ExistingFile {
    name: String,
    ext: Option<String>,
    size_bytes: i64,
    mtime_ns: i64,
    kind: String,
    content_indexed: bool,
    extract_version: u32,
    status: String,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    ext TEXT,
    size_bytes INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    kind TEXT NOT NULL,
    content_indexed INTEGER NOT NULL DEFAULT 0,
    extract_version INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'indexed',
    indexed_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS texts (
    path TEXT PRIMARY KEY REFERENCES files(path) ON DELETE CASCADE,
    content TEXT NOT NULL,
    extract_version INTEGER NOT NULL
);

-- Normal FTS5, not contentless: contentless tables reject UPDATE and
-- DELETE, and this index must update rows when files change.
CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(path, name, content);

CREATE TABLE IF NOT EXISTS checkpoint (
    root TEXT PRIMARY KEY,
    cursor TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Open the store at `path`, creating it and applying migrations if needed.
///
/// The database uses WAL and foreign keys. A missing file is a new empty
/// index; an existing database is migrated to [`SCHEMA_VERSION`] if it is
/// behind.
pub fn open(path: &Path) -> rusqlite::Result<Store> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrate(&conn)?;
    Ok(Store { conn })
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Insert or update one file, its extracted text, and its FTS row.
    ///
    /// The whole operation is one transaction. Upserting an unchanged record
    /// is a no-op, so repeated scans and repeated watcher events converge.
    /// `indexed_at` is Unix milliseconds and changes only on a real change.
    pub fn upsert_file(&self, record: &FileRecord) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let existing = tx
            .query_row(
                "SELECT name, ext, size_bytes, mtime_ns, kind, content_indexed, \
                 extract_version, status \
                 FROM files WHERE path = ?1",
                params![record.path],
                |row| {
                    Ok(ExistingFile {
                        name: row.get(0)?,
                        ext: row.get(1)?,
                        size_bytes: row.get(2)?,
                        mtime_ns: row.get(3)?,
                        kind: row.get(4)?,
                        content_indexed: row.get(5)?,
                        extract_version: row.get(6)?,
                        status: row.get(7)?,
                    })
                },
            )
            .optional()?;

        let indexed_text: Option<String> = tx
            .query_row(
                "SELECT content FROM texts WHERE path = ?1",
                params![record.path],
                |row| row.get::<_, String>(0),
            )
            .optional()?;

        let same = match &existing {
            Some(current) => {
                current.name == record.name
                    && current.ext == record.ext
                    && current.size_bytes == record.size_bytes as i64
                    && current.mtime_ns == record.mtime_ns
                    && current.kind == record.kind
                    && current.content_indexed == record.content_indexed
                    && current.extract_version == record.extract_version
                    && current.status == record.status
                    && indexed_text.as_deref()
                        == record.content.as_deref().filter(|_| record.content_indexed)
            }
            None => false,
        };

        if same {
            tx.commit()?;
            return Ok(());
        }

        tx.execute(
            "INSERT INTO files(path, name, ext, size_bytes, mtime_ns, kind, \
             content_indexed, extract_version, status, indexed_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
             ON CONFLICT(path) DO UPDATE SET \
             name = excluded.name, ext = excluded.ext, \
             size_bytes = excluded.size_bytes, mtime_ns = excluded.mtime_ns, \
             kind = excluded.kind, content_indexed = excluded.content_indexed, \
             extract_version = excluded.extract_version, status = excluded.status, \
             indexed_at = excluded.indexed_at",
            params![
                record.path,
                record.name,
                record.ext,
                record.size_bytes as i64,
                record.mtime_ns,
                record.kind,
                record.content_indexed,
                record.extract_version,
                record.status,
                now_millis()
            ],
        )?;

        if record.content_indexed {
            tx.execute(
                "INSERT INTO texts(path, content, extract_version) \
                 VALUES (?1, ?2, ?3) \
                 ON CONFLICT(path) DO UPDATE SET \
                 content = excluded.content, \
                 extract_version = excluded.extract_version",
                params![
                    record.path,
                    record.content.as_deref().unwrap_or(""),
                    record.extract_version
                ],
            )?;
        } else {
            tx.execute("DELETE FROM texts WHERE path = ?1", params![record.path])?;
        }

        let fts_content = if record.content_indexed {
            record.content.as_deref().unwrap_or("")
        } else {
            ""
        };
        tx.execute(
            "DELETE FROM files_fts WHERE path = ?1",
            params![record.path],
        )?;
        tx.execute(
            "INSERT INTO files_fts(path, name, content) VALUES (?1, ?2, ?3)",
            params![record.path, record.name, fts_content],
        )?;

        tx.commit()?;
        Ok(())
    }

    /// Delete one file and its text and FTS rows. Missing paths are a no-op.
    pub fn remove_file(&self, path: &str) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM texts WHERE path = ?1", params![path])?;
        tx.execute("DELETE FROM files WHERE path = ?1", params![path])?;
        tx.execute("DELETE FROM files_fts WHERE path = ?1", params![path])?;
        tx.commit()?;
        Ok(())
    }
}

/// A persisted scan checkpoint for one root.
///
/// `cursor` is an opaque token owned by the scanner (today the last committed
/// path); `updated_at` is Unix milliseconds. The row is replaced, not
/// appended, so a root has at most one checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub root: String,
    pub cursor: String,
    pub updated_at: i64,
}

impl Store {
    /// Read the checkpoint for `root`, or `None` when none exists.
    pub fn get_checkpoint(&self, root: &str) -> rusqlite::Result<Option<Checkpoint>> {
        self.conn
            .query_row(
                "SELECT root, cursor, updated_at FROM checkpoint WHERE root = ?1",
                params![root],
                |row| {
                    Ok(Checkpoint {
                        root: row.get(0)?,
                        cursor: row.get(1)?,
                        updated_at: row.get(2)?,
                    })
                },
            )
            .optional()
    }

    /// Replace the checkpoint for `root` with `cursor`.
    ///
    /// The write is one transaction, so a crash cannot leave a half-written
    /// cursor. Saving the same cursor twice is allowed and only refreshes
    /// `updated_at`.
    pub fn save_checkpoint(&self, root: &str, cursor: &str) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO checkpoint (root, cursor, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(root) DO UPDATE SET cursor = excluded.cursor, updated_at = excluded.updated_at",
            params![root, cursor, now_millis()],
        )?;
        tx.commit()
    }

    /// Delete the checkpoint for `root`. Missing is not an error.
    pub fn clear_checkpoint(&self, root: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM checkpoint WHERE root = ?1", params![root])
            .map(|_| ())
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before UNIX epoch")
        .as_millis() as i64
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::open;
    use tempfile::TempDir;

    fn open_temp() -> (TempDir, super::Store) {
        let dir = TempDir::new().expect("temp dir");
        let path = dir.path().join("index.db");
        let store = open(&path).expect("open store");
        (dir, store)
    }

    #[test]
    fn open_creates_the_v1_schema_with_wal_and_fts5() {
        let (_dir, store) = open_temp();
        let conn = store.connection();

        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("read user_version");
        assert_eq!(version, 1);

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
        assert_eq!(version, 1);

        let rows: i64 = store
            .connection()
            .query_row("SELECT count(*) FROM files", [], |row| row.get(0))
            .expect("count files");
        assert_eq!(rows, 1);
    }

    fn record(path: &str, content: Option<&str>) -> super::FileRecord {
        let path = std::path::Path::new(path);
        super::FileRecord {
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
        store: &super::Store,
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

        store.save_checkpoint("root", "b.txt").expect("save");
        let stored = store.get_checkpoint("root").expect("get").expect("present");
        assert_eq!(stored.root, "root");
        assert_eq!(stored.cursor, "b.txt");
        assert!(stored.updated_at > 0);

        store.save_checkpoint("root", "c.txt").expect("overwrite");
        let stored = store.get_checkpoint("root").expect("get").expect("present");
        assert_eq!(stored.cursor, "c.txt");

        store.clear_checkpoint("root").expect("clear");
        assert!(store
            .get_checkpoint("root")
            .expect("get after clear")
            .is_none());
    }

    #[test]
    fn checkpoint_survives_reopen_and_missing_root_is_not_an_error() {
        let dir = TempDir::new().expect("temp dir");
        let path = dir.path().join("index.db");
        {
            let store = open(&path).expect("open");
            store.save_checkpoint("root", "z.txt").expect("save");
        }

        let store = open(&path).expect("reopen");
        let stored = store.get_checkpoint("root").expect("get").expect("present");
        assert_eq!(stored.cursor, "z.txt");

        store.clear_checkpoint("absent").expect("clear missing");
        assert!(store
            .get_checkpoint("absent")
            .expect("get absent")
            .is_none());
    }
}
