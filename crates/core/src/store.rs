//! SQLite store for the index.

use std::path::Path;

use rusqlite::Connection;

pub const SCHEMA_VERSION: i32 = 1;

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
}
