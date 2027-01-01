//! SQLite store for the index.

use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::logging::{self, ErrorKind};
use crate::query::{Query, QueryPart};

pub const SCHEMA_VERSION: i32 = 2;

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

const SCHEMA: &str = include_str!("../../migrations/0001_init.sql");
const MIGRATION_0002: &str = include_str!("../../migrations/0002_indexes.sql");

/// Open the store at `path`, creating it and applying migrations if needed.
///
/// The database uses WAL and foreign keys. A missing file is a new empty
/// index; an existing database is migrated to [`SCHEMA_VERSION`] if it is
/// behind.
pub fn open(path: &Path) -> rusqlite::Result<Store> {
    let started = Instant::now();
    match open_inner(path) {
        Ok(store) => Ok(store),
        Err(err) => {
            logging::emit(&logging::failure(
                "store",
                "open",
                ErrorKind::from_rusqlite(&err),
                Some(path),
                None,
                None,
                started.elapsed().as_millis() as u64,
            ));
            Err(err)
        }
    }
}

fn open_inner(path: &Path) -> rusqlite::Result<Store> {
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
        let started = Instant::now();
        match self.upsert_file_inner(record) {
            Ok(()) => Ok(()),
            Err(err) => {
                logging::emit(&logging::failure(
                    "store",
                    "upsert",
                    ErrorKind::from_rusqlite(&err),
                    None,
                    Some(Path::new(&record.path)),
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(err)
            }
        }
    }

    fn upsert_file_inner(&self, record: &FileRecord) -> rusqlite::Result<()> {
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

        if !record.content_indexed && indexed_text.is_some() {
            logging::emit(&logging::guard(
                "store",
                "content_guard",
                None,
                Some(Path::new(&record.path)),
                0,
            ));
        }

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
        let started = Instant::now();
        match self.remove_file_inner(path) {
            Ok(()) => Ok(()),
            Err(err) => {
                logging::emit(&logging::failure(
                    "store",
                    "remove",
                    ErrorKind::from_rusqlite(&err),
                    None,
                    Some(Path::new(path)),
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(err)
            }
        }
    }

    fn remove_file_inner(&self, path: &str) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM texts WHERE path = ?1", params![path])?;
        tx.execute("DELETE FROM files WHERE path = ?1", params![path])?;
        tx.execute("DELETE FROM files_fts WHERE path = ?1", params![path])?;
        tx.commit()?;
        Ok(())
    }

    /// Query files, applying `type:`, `size:`, and `date:` filters in SQL.
    ///
    /// Terms and phrases are not filtered here; they are handled by the
    /// MATCH expression in the search layer.
    pub fn query_files(&self, query: &Query) -> rusqlite::Result<Vec<FileRecord>> {
        let sql = filter_sql(query)?;
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], record_from_row)?;
        rows.collect()
    }

    /// Query one page of files, applying `type:`, `size:`, and `date:`
    /// filters in SQL.
    ///
    /// Returns the page records plus `has_more`: true when more rows exist
    /// beyond `offset + limit`. Rows are ordered by path.
    pub fn query_paged(
        &self,
        query: &Query,
        limit: usize,
        offset: usize,
    ) -> rusqlite::Result<(Vec<FileRecord>, bool)> {
        let sql = filter_sql(query)?;
        let window = offset.saturating_add(limit);
        let fetch = window.saturating_add(1);
        let sql = format!("{} LIMIT {} OFFSET {}", sql, fetch, offset);
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows: Vec<FileRecord> = Vec::new();
        for r in stmt.query_map([], record_from_row)? {
            rows.push(r?);
        }
        let has_more = rows.len() > limit;
        let records = rows.into_iter().take(limit).collect();
        Ok((records, has_more))
    }

    /// Query files that match an FTS5 expression and the parsed filters.
    ///
    /// The match expression is bound as a parameter, never concatenated into
    /// SQL. Terms and phrases are handled by FTS5; `type:`, `size:`, and
    /// `date:` filters remain SQL predicates. Rows are ordered by path.
    pub fn query_matching(
        &self,
        query: &Query,
        match_expr: &str,
    ) -> rusqlite::Result<Vec<FileRecord>> {
        let mut sql = String::from(
            "SELECT f.path, f.name, f.ext, f.size_bytes, f.mtime_ns, f.kind, \
             f.content_indexed, f.extract_version, f.status, f.indexed_at, \
             t.content \
             FROM files AS f LEFT JOIN texts AS t ON t.path = f.path \
             WHERE f.path IN (SELECT path FROM files_fts WHERE files_fts MATCH ?1)",
        );
        append_filters(&mut sql, query);
        sql.push_str(" ORDER BY f.path");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![match_expr], record_from_row)?;
        rows.collect()
    }

    /// Query the newest `limit` files by mtime, with their content.
    pub fn query_newest(&self, limit: usize) -> rusqlite::Result<Vec<FileRecord>> {
        let sql = String::from(
            "SELECT f.path, f.name, f.ext, f.size_bytes, f.mtime_ns, f.kind, \
             f.content_indexed, f.extract_version, f.status, f.indexed_at, \
             t.content \
             FROM files AS f LEFT JOIN texts AS t ON t.path = f.path \
             ORDER BY f.mtime_ns DESC \
             LIMIT ?",
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit as i64], record_from_row)?;
        rows.collect()
    }
}

fn filter_sql(query: &Query) -> rusqlite::Result<String> {
    let mut sql = String::from(
        "SELECT f.path, f.name, f.ext, f.size_bytes, f.mtime_ns, f.kind, \
         f.content_indexed, f.extract_version, f.status, f.indexed_at, \
         t.content \
         FROM files AS f LEFT JOIN texts AS t ON t.path = f.path \
         WHERE 1=1",
    );
    append_filters(&mut sql, query);
    sql.push_str(" ORDER BY f.path");
    Ok(sql)
}

fn append_filters(sql: &mut String, query: &Query) {
    for part in &query.parts {
        match part {
            QueryPart::Type(ext) => {
                let escaped = ext.replace('\'', "''");
                sql.push_str(&format!(" AND f.ext = '{}'", escaped));
            }
            QueryPart::Size(spec) => {
                if let Some((op, bytes)) = parse_size_spec(spec) {
                    sql.push_str(&format!(" AND f.size_bytes {op} {}", bytes));
                }
            }
            QueryPart::Date(spec) => {
                if let Some((op, ns)) = parse_date_spec(spec) {
                    sql.push_str(&format!(" AND f.mtime_ns {op} {}", ns));
                }
            }
            _ => {}
        }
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

fn record_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<FileRecord> {
    Ok(FileRecord {
        path: row.get(0)?,
        name: row.get(1)?,
        ext: row.get(2)?,
        size_bytes: row.get::<_, i64>(3)? as u64,
        mtime_ns: row.get::<_, i64>(4)?,
        kind: row.get(5)?,
        content_indexed: row.get::<_, i64>(6)? != 0,
        extract_version: row.get::<_, i64>(7)? as u32,
        status: row.get(8)?,
        content: row.get(10)?,
    })
}

fn parse_size_spec(spec: &str) -> Option<(String, i64)> {
    let mut chars = spec.chars();
    let op = match chars.next()? {
        '>' => ">",
        '<' => "<",
        '=' => "=",
        _ => return None,
    };
    let rest: String = chars.collect();
    let digits_end = rest.find(|c: char| !c.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let digits = &rest[..digits_end];
    let unit = &rest[digits_end..];
    let multiplier: i64 = match unit {
        "b" => 1,
        "kb" => 1024,
        "mb" => 1024 * 1024,
        "gb" => 1024 * 1024 * 1024,
        _ => return None,
    };
    let value: i64 = digits.parse().ok()?;
    let bytes = value.checked_mul(multiplier)?;
    Some((op.to_string(), bytes))
}

fn parse_date_spec(spec: &str) -> Option<(String, i64)> {
    let mut chars = spec.chars();
    let op = match chars.next()? {
        '>' => ">=",
        '<' => "<",
        '=' => "=",
        _ => return None,
    };
    let date_part: String = chars.collect();
    if date_part.len() != 10
        || date_part.as_bytes().get(4) != Some(&b'-')
        || date_part.as_bytes().get(7) != Some(&b'-')
    {
        return None;
    }
    let year: i64 = date_part[0..4].parse().ok()?;
    let month: i64 = date_part[5..7].parse().ok()?;
    let day: i64 = date_part[8..10].parse().ok()?;
    // Days from civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let m = if month > 2 { month - 3 } else { month + 9 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era
        .checked_mul(146_097)
        .and_then(|value| value.checked_add(doe))
        .and_then(|value| value.checked_sub(719_468))?;
    // The index stores nanoseconds since the UNIX epoch in i64. Dates outside
    // the supported range must not wrap or panic; the filter is skipped.
    let ns = days.checked_mul(86_400_000_000_000)?;
    Some((op.to_string(), ns))
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.execute_batch(MIGRATION_0002)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}
