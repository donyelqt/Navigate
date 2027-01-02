//! SQLite store for the index.

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::logging::{self, ErrorKind};
use crate::query::{parse_date_spec, parse_size_spec, Query, QueryPart};

pub const SCHEMA_VERSION: i32 = 3;

/// Maximum rows returned by [`Store::query_newest`].
///
/// The typo fallback asks for 50 rows. Callers that need a bounded page with
/// offsets should use [`Store::query_paged`] instead of passing a very large
/// limit; `usize::MAX` is clamped to this value rather than cast to `-1`.
pub const MAX_NEWEST_LIMIT: usize = 1000;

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

/// Content policy for one upsert.
///
/// `Replace` keeps the current behavior: a metadata-only record purges staged
/// text and FTS content. `Preserve` accepts a metadata-only record and keeps
/// the staged text, FTS content, and content flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContentPolicy {
    /// Replace text and metadata, purging staged text when the record has none.
    #[default]
    Replace,
    /// Preserve staged text and flags while updating metadata.
    Preserve,
}

/// Errors for the explicit policy upsert.
#[derive(Debug)]
pub enum UpsertError {
    /// The database operation failed.
    Db(rusqlite::Error),
    /// Preserve was called with a record that carries content or an indexed flag.
    PreserveRequiresMetadataOnly,
}

impl fmt::Display for UpsertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpsertError::Db(err) => write!(f, "{err}"),
            UpsertError::PreserveRequiresMetadataOnly => {
                write!(f, "preserve requires a metadata-only record")
            }
        }
    }
}

impl std::error::Error for UpsertError {}

impl From<rusqlite::Error> for UpsertError {
    fn from(err: rusqlite::Error) -> Self {
        UpsertError::Db(err)
    }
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
const MIGRATION_0003: &str = include_str!("../../migrations/0003_checkpoint_schema.sql");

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
    conn.busy_timeout(Duration::from_secs(5))?;
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(rusqlite::Error::InvalidParameterName(format!(
            "database schema version {version} is newer than this build ({SCHEMA_VERSION})"
        )));
    }
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    if version < SCHEMA_VERSION {
        let backup = backup_path(path);
        let had_backup = version > 0;
        if had_backup {
            backup_database(&conn, &backup)?;
        }
        if let Err(err) = migrate(&conn) {
            drop(conn);
            quarantine(path, &backup, had_backup)?;
            return Err(err);
        }
    }
    Ok(Store { conn })
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("db.bak")
}

fn backup_database(conn: &Connection, backup: &Path) -> rusqlite::Result<()> {
    match fs::remove_file(backup) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let quoted = backup.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{quoted}'"))?;
    Ok(())
}

fn failed_path(path: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    path.with_extension(format!("db.failed.{nanos}"))
}

fn quarantine(path: &Path, backup: &Path, had_backup: bool) -> rusqlite::Result<()> {
    let failed = failed_path(path);
    match fs::rename(path, &failed) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let _ = fs::remove_file(format!("{}-wal", path.display()));
    let _ = fs::remove_file(format!("{}-shm", path.display()));
    if had_backup {
        fs::copy(backup, path)?;
    }
    Ok(())
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Whether `path` is present in the `files` table.
    ///
    /// Curated read used by the organizer before opening or revealing an
    /// indexed file.
    pub fn is_indexed(&self, path: &str) -> rusqlite::Result<bool> {
        self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE path = ?1)",
            [path],
            |row| row.get(0),
        )
    }

    /// Read every persisted settings row in key order.
    ///
    /// Curated read used by the organizer when loading settings.
    pub fn load_settings(&self) -> rusqlite::Result<Vec<(String, String)>> {
        let mut statement = self
            .conn
            .prepare("SELECT key, value FROM settings ORDER BY key")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    /// Write both settings rows in one transaction.
    ///
    /// Curated write used by the organizer when saving settings.
    pub fn save_settings(&self, compact: bool, theme: &str) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut statement = tx.prepare(
                "INSERT INTO settings(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            statement.execute(params!["compact", if compact { "true" } else { "false" }])?;
            statement.execute(params!["theme", theme])?;
        }
        tx.commit()
    }

    /// Raw connection for fuzz, audit oracles, test setup, and core-internal reads.
    ///
    /// Public production callers outside core must use the curated read and write
    /// methods on [`Store`]. Hidden from generated docs to keep the public API
    /// curated.
    #[doc(hidden)]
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
        match self.upsert_file_inner(record, ContentPolicy::Replace) {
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

    /// Insert or update one file under an explicit content policy.
    ///
    /// `ContentPolicy::Replace` keeps the current `upsert_file` semantics.
    /// `ContentPolicy::Preserve` accepts a metadata-only record and keeps the
    /// staged `texts` row, `files_fts` content, and content flags. It updates
    /// metadata and `indexed_at` in one transaction. Incoming content is
    /// rejected for preserve so it can never be silently dropped.
    pub fn upsert_file_policy(
        &self,
        record: &FileRecord,
        policy: ContentPolicy,
    ) -> Result<(), UpsertError> {
        if policy == ContentPolicy::Preserve && (record.content.is_some() || record.content_indexed)
        {
            logging::emit(&logging::failure(
                "store",
                "preserve_reject",
                ErrorKind::Invalid,
                None,
                Some(Path::new(&record.path)),
                None,
                0,
            ));
            return Err(UpsertError::PreserveRequiresMetadataOnly);
        }

        let started = Instant::now();
        match self.upsert_file_inner(record, policy) {
            Ok(()) => Ok(()),
            Err(err) => {
                logging::emit(&logging::failure(
                    "store",
                    "upsert_preserve",
                    ErrorKind::from_rusqlite(&err),
                    None,
                    Some(Path::new(&record.path)),
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(UpsertError::Db(err))
            }
        }
    }

    fn upsert_file_inner(
        &self,
        record: &FileRecord,
        policy: ContentPolicy,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        Self::upsert_file_tx(&tx, record, policy)?;
        tx.commit()
    }

    fn upsert_file_tx(
        tx: &Transaction<'_>,
        record: &FileRecord,
        policy: ContentPolicy,
    ) -> rusqlite::Result<()> {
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
                let metadata_same = current.name == record.name
                    && current.ext == record.ext
                    && current.size_bytes == record.size_bytes as i64
                    && current.mtime_ns == record.mtime_ns
                    && current.kind == record.kind
                    && current.status == record.status;
                if policy == ContentPolicy::Preserve {
                    metadata_same
                } else {
                    metadata_same
                        && current.content_indexed == record.content_indexed
                        && current.extract_version == record.extract_version
                        && indexed_text.as_deref()
                            == record.content.as_deref().filter(|_| record.content_indexed)
                }
            }
            None => false,
        };

        if same {
            return Ok(());
        }

        match policy {
            ContentPolicy::Replace => {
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
            }
            ContentPolicy::Preserve => match &existing {
                None => {
                    tx.execute(
                        "INSERT INTO files(path, name, ext, size_bytes, mtime_ns, kind, \
                         content_indexed, extract_version, status, indexed_at) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9)",
                        params![
                            record.path,
                            record.name,
                            record.ext,
                            record.size_bytes as i64,
                            record.mtime_ns,
                            record.kind,
                            record.extract_version,
                            record.status,
                            now_millis()
                        ],
                    )?;
                    tx.execute(
                        "INSERT INTO files_fts(path, name, content) VALUES (?1, ?2, '')",
                        params![record.path, record.name],
                    )?;
                }
                Some(_) => {
                    tx.execute(
                        "UPDATE files SET name = ?1, ext = ?2, size_bytes = ?3, \
                         mtime_ns = ?4, kind = ?5, status = ?6, indexed_at = ?7 \
                         WHERE path = ?8",
                        params![
                            record.name,
                            record.ext,
                            record.size_bytes as i64,
                            record.mtime_ns,
                            record.kind,
                            record.status,
                            now_millis(),
                            record.path
                        ],
                    )?;

                    let fts_name: Option<String> = tx
                        .query_row(
                            "SELECT name FROM files_fts WHERE path = ?1",
                            params![record.path],
                            |row| row.get(0),
                        )
                        .optional()?;
                    match fts_name {
                        Some(current_name) if current_name != record.name => {
                            tx.execute(
                                "UPDATE files_fts SET name = ?1 WHERE path = ?2",
                                params![record.name, record.path],
                            )?;
                        }
                        Some(_) => {}
                        None => {
                            let text: Option<String> = tx
                                .query_row(
                                    "SELECT content FROM texts WHERE path = ?1",
                                    params![record.path],
                                    |row| row.get(0),
                                )
                                .optional()?;
                            tx.execute(
                                "INSERT INTO files_fts(path, name, content) VALUES (?1, ?2, ?3)",
                                params![record.path, record.name, text.unwrap_or_default()],
                            )?;
                        }
                    }
                }
            },
        }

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
        Self::remove_file_in_tx(&tx, path)?;
        tx.commit()
    }

    /// Begin a write transaction on the store connection.
    ///
    /// The caller owns the transaction: commit it or drop it to roll back.
    pub fn transaction(&self) -> rusqlite::Result<Transaction<'_>> {
        self.conn.unchecked_transaction()
    }

    /// Upsert one file inside an existing transaction.
    ///
    /// The caller owns the transaction and commits or rolls it back.
    pub fn upsert_file_in_tx(tx: &Transaction<'_>, record: &FileRecord) -> rusqlite::Result<()> {
        Self::upsert_file_tx(tx, record, ContentPolicy::Replace)
    }

    /// Delete one file and its text and FTS rows inside an existing transaction.
    ///
    /// Missing paths are a no-op. The caller owns the transaction.
    pub fn remove_file_in_tx(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<()> {
        tx.execute("DELETE FROM texts WHERE path = ?1", params![path])?;
        tx.execute("DELETE FROM files WHERE path = ?1", params![path])?;
        tx.execute("DELETE FROM files_fts WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// Remove rows under `root_key` that are not in `known`, inside `tx`.
    ///
    /// The root prefix is exact: `/` prunes only filesystem-root children and
    /// a normal root prunes that root and its descendants. An empty root key
    /// is an error. Missing rows are deleted with their text and FTS rows.
    pub fn prune_root_in_tx(
        tx: &Transaction<'_>,
        root_key: &str,
        known: &HashSet<String>,
    ) -> rusqlite::Result<usize> {
        let prefix = if root_key.is_empty() {
            return Err(rusqlite::Error::InvalidParameterName(
                "root key must not be empty".to_string(),
            ));
        } else if root_key == "/" {
            "/".to_string()
        } else {
            let escaped = root_key
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            format!("{escaped}/")
        };
        let pattern = format!("{prefix}%");
        let mut statement =
            tx.prepare("SELECT path FROM files WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'")?;
        let existing: Vec<String> = statement
            .query_map([root_key, pattern.as_str()], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        drop(statement);

        let mut removed = 0;
        for path in existing {
            if !known.contains(&path) {
                Self::remove_file_in_tx(tx, &path)?;
                removed += 1;
            }
        }
        Ok(removed)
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
    /// beyond `offset + limit`. A zero limit returns an empty page with
    /// `has_more` false; rows are ordered by path.
    pub fn query_paged(
        &self,
        query: &Query,
        limit: usize,
        offset: usize,
    ) -> rusqlite::Result<(Vec<FileRecord>, bool)> {
        let offset_i64 = i64::try_from(offset).map_err(|_| {
            rusqlite::Error::InvalidParameterName("pagination offset exceeds i64".to_string())
        })?;
        let limit_i64 = i64::try_from(limit).map_err(|_| {
            rusqlite::Error::InvalidParameterName("pagination limit exceeds i64".to_string())
        })?;
        if limit == 0 {
            self.validate_filters(query)?;
            return Ok((Vec::new(), false));
        }
        let fetch_i64 = limit_i64.checked_add(1).ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("pagination fetch exceeds i64".to_string())
        })?;
        offset_i64.checked_add(fetch_i64).ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("pagination window exceeds i64".to_string())
        })?;
        let sql = format!("{} LIMIT ?1 OFFSET ?2", filter_sql(query)?);
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows: Vec<FileRecord> = Vec::new();
        for r in stmt.query_map(params![fetch_i64, offset_i64], record_from_row)? {
            rows.push(r?);
        }
        let has_more = rows.len() > limit_i64 as usize;
        let records = rows.into_iter().take(limit).collect();
        Ok((records, has_more))
    }

    /// Prepare the filter SQL for a query without reading rows.
    ///
    /// Used by callers that only need to validate a query before choosing a
    /// page size. Invalid filters are an error rather than a skipped predicate.
    pub fn validate_filters(&self, query: &Query) -> rusqlite::Result<()> {
        let sql = filter_sql(query)?;
        self.conn.prepare(&sql).map(|_| ())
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
        append_filters(&mut sql, query)?;
        sql.push_str(" ORDER BY f.path");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![match_expr], record_from_row)?;
        rows.collect()
    }

    /// Query the newest `limit` files by mtime, with their content.
    ///
    /// The limit is clamped to [`MAX_NEWEST_LIMIT`]; `usize::MAX` is not passed
    /// through to SQLite as `-1`.
    pub fn query_newest(&self, limit: usize) -> rusqlite::Result<Vec<FileRecord>> {
        let sql = String::from(
            "SELECT f.path, f.name, f.ext, f.size_bytes, f.mtime_ns, f.kind, \
             f.content_indexed, f.extract_version, f.status, f.indexed_at, \
             t.content \
             FROM files AS f LEFT JOIN texts AS t ON t.path = f.path \
             ORDER BY f.mtime_ns DESC \
             LIMIT ?",
        );
        let limit = limit.min(MAX_NEWEST_LIMIT);
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit as i64], record_from_row)?;
        rows.collect()
    }
}

/// True when a record satisfies every type, size, and date filter in `query`.
///
/// Terms and phrases do not filter records here; they are handled by the FTS
/// match expression. Callers must pass a query produced by `parse_query`; an
/// unparseable filter makes the predicate false rather than silently
/// matching. [`Store::query_files`] rejects such filters at the boundary.
pub fn record_matches_filters(record: &FileRecord, query: &Query) -> bool {
    query.parts.iter().all(|part| match part {
        QueryPart::Type(ext) => record.ext.as_deref() == Some(ext),
        QueryPart::Size(spec) => parse_size_spec(spec)
            .is_some_and(|(op, bytes)| compare_i128(record.size_bytes as i128, &op, bytes as i128)),
        QueryPart::Date(spec) => parse_date_spec(spec)
            .is_some_and(|(op, ns)| compare_i128(record.mtime_ns as i128, &op, ns as i128)),
        _ => true,
    })
}

fn compare_i128(value: i128, op: &str, bound: i128) -> bool {
    match op {
        ">" => value > bound,
        "<" => value < bound,
        ">=" => value >= bound,
        "=" => value == bound,
        _ => false,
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
    append_filters(&mut sql, query)?;
    sql.push_str(" ORDER BY f.path");
    Ok(sql)
}

fn append_filters(sql: &mut String, query: &Query) -> rusqlite::Result<()> {
    for part in &query.parts {
        match part {
            QueryPart::Type(ext) => {
                let escaped = ext.replace('\'', "''");
                sql.push_str(&format!(" AND f.ext = '{}'", escaped));
            }
            QueryPart::Size(spec) => {
                let (op, bytes) = parse_size_spec(spec).ok_or_else(|| {
                    rusqlite::Error::InvalidParameterName("invalid size filter".to_string())
                })?;
                sql.push_str(&format!(" AND f.size_bytes {op} {}", bytes));
            }
            QueryPart::Date(spec) => {
                let (op, ns) = parse_date_spec(spec).ok_or_else(|| {
                    rusqlite::Error::InvalidParameterName("invalid date filter".to_string())
                })?;
                sql.push_str(&format!(" AND f.mtime_ns {op} {}", ns));
            }
            _ => {}
        }
    }
    Ok(())
}

/// A persisted scan checkpoint for one root.
///
/// `committed` is the number of scanned entries covered, and
/// `prefix_fingerprint` is the hex FNV-1a fingerprint of exactly those
/// entries. `complete` is true when the checkpoint covers every entry, and
/// `batch_size` is the batch that produced the row. `updated_at` is Unix
/// milliseconds and is stamped by [`Store::save_checkpoint`]. The table also
/// keeps a legacy `cursor` column for old-binary compatibility; new code
/// reads the structured fields. Compatibility is one-way: a row written only
/// by an old binary leaves the structured fields at their defaults, so new
/// code starts a cold scan instead of resuming. The row is replaced, not
/// appended, so a root has at most one checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub root: String,
    pub committed: usize,
    pub prefix_fingerprint: String,
    pub complete: bool,
    pub batch_size: usize,
    pub updated_at: i64,
}

impl Store {
    /// Read the checkpoint for `root`, or `None` when none exists.
    pub fn get_checkpoint(&self, root: &str) -> rusqlite::Result<Option<Checkpoint>> {
        self.conn
            .query_row(
                "SELECT root, committed, prefix_fingerprint, complete, batch_size, updated_at \
                 FROM checkpoint WHERE root = ?1",
                params![root],
                |row| {
                    Ok(Checkpoint {
                        root: row.get(0)?,
                        committed: row.get::<_, i64>(1)? as usize,
                        prefix_fingerprint: row.get(2)?,
                        complete: row.get::<_, i64>(3)? != 0,
                        batch_size: row.get::<_, i64>(4)? as usize,
                        updated_at: row.get(5)?,
                    })
                },
            )
            .optional()
    }

    /// Save `checkpoint` for its root, stamping `updated_at` with the current
    /// time and writing the legacy cursor form for old-binary compatibility.
    ///
    /// The write is one transaction, so a crash cannot leave a half-written
    /// checkpoint. Saving the same state twice is allowed and only refreshes
    /// `updated_at`.
    pub fn save_checkpoint(&self, checkpoint: &Checkpoint) -> rusqlite::Result<()> {
        let cursor = format!(
            "{}\u{1f}{}",
            checkpoint.committed, checkpoint.prefix_fingerprint
        );
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO checkpoint \
             (root, cursor, committed, prefix_fingerprint, complete, batch_size, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(root) DO UPDATE SET
                 cursor = excluded.cursor,
                 committed = excluded.committed,
                 prefix_fingerprint = excluded.prefix_fingerprint,
                 complete = excluded.complete,
                 batch_size = excluded.batch_size,
                 updated_at = excluded.updated_at",
            params![
                checkpoint.root,
                cursor,
                checkpoint.committed as i64,
                checkpoint.prefix_fingerprint.as_str(),
                checkpoint.complete as i64,
                checkpoint.batch_size as i64,
                now_millis(),
            ],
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

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.execute_batch(MIGRATION_0002)?;
    tx.execute_batch(MIGRATION_0003)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod preserve_tests {
    use super::*;
    use tempfile::TempDir;

    fn record(
        path: &str,
        name: &str,
        size: u64,
        mtime: i64,
        content: Option<&str>,
        content_indexed: bool,
        extract_version: u32,
    ) -> FileRecord {
        FileRecord {
            path: path.to_string(),
            name: name.to_string(),
            ext: Some("txt".to_string()),
            size_bytes: size,
            mtime_ns: mtime,
            kind: "file".to_string(),
            content_indexed,
            extract_version,
            status: "indexed".to_string(),
            content: content.map(str::to_string),
        }
    }

    fn open_store() -> (TempDir, Store) {
        let dir = TempDir::new().expect("temp dir");
        let store = open(&dir.path().join("index.db")).expect("open store");
        (dir, store)
    }

    fn scalar<T: rusqlite::types::FromSql>(store: &Store, sql: &str, path: &str) -> T {
        store
            .connection()
            .query_row(sql, params![path], |row| row.get(0))
            .expect("read scalar")
    }

    fn count(store: &Store, table: &str, path: &str) -> i64 {
        scalar(
            store,
            &format!("SELECT count(*) FROM {table} WHERE path = ?1"),
            path,
        )
    }

    fn match_count(store: &Store, term: &str) -> i64 {
        store
            .connection()
            .query_row(
                "SELECT count(*) FROM files_fts WHERE files_fts MATCH ?1",
                params![term],
                |row| row.get(0),
            )
            .expect("count match")
    }

    #[test]
    fn preserve_new_row_inserts_metadata_only() {
        let (_dir, store) = open_store();
        let rec = record("/data/new.txt", "new.txt", 12, 100, None, false, 7);

        store
            .upsert_file_policy(&rec, ContentPolicy::Preserve)
            .expect("preserve new row");

        assert!(!scalar::<bool>(
            &store,
            "SELECT content_indexed FROM files WHERE path = ?1",
            "/data/new.txt"
        ));
        assert_eq!(
            scalar::<u32>(
                &store,
                "SELECT extract_version FROM files WHERE path = ?1",
                "/data/new.txt"
            ),
            7
        );
        assert_eq!(count(&store, "texts", "/data/new.txt"), 0);
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT name FROM files_fts WHERE path = ?1",
                "/data/new.txt"
            ),
            "new.txt"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/new.txt"
            ),
            ""
        );
        assert_eq!(match_count(&store, "new"), 1);
    }

    #[test]
    fn preserve_existing_text_updates_metadata_and_keeps_flags() {
        let (_dir, store) = open_store();
        let seed = record(
            "/data/a.txt",
            "a.txt",
            10,
            100,
            Some("alpha stale"),
            true,
            7,
        );
        store.upsert_file(&seed).expect("seed");

        let rec = record("/data/a.txt", "renamed.txt", 20, 200, None, false, 9);
        store
            .upsert_file_policy(&rec, ContentPolicy::Preserve)
            .expect("preserve existing");

        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM texts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
        assert_eq!(
            scalar::<u32>(
                &store,
                "SELECT extract_version FROM texts WHERE path = ?1",
                "/data/a.txt"
            ),
            7
        );
        assert!(scalar::<bool>(
            &store,
            "SELECT content_indexed FROM files WHERE path = ?1",
            "/data/a.txt"
        ));
        assert_eq!(
            scalar::<u32>(
                &store,
                "SELECT extract_version FROM files WHERE path = ?1",
                "/data/a.txt"
            ),
            7
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT name FROM files WHERE path = ?1",
                "/data/a.txt"
            ),
            "renamed.txt"
        );
        assert_eq!(
            scalar::<i64>(
                &store,
                "SELECT size_bytes FROM files WHERE path = ?1",
                "/data/a.txt"
            ),
            20
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT name FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "renamed.txt"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
        assert_eq!(count(&store, "texts", "/data/a.txt"), 1);
        assert_eq!(count(&store, "files_fts", "/data/a.txt"), 1);
        assert_eq!(match_count(&store, "stale"), 1);
        assert_eq!(match_count(&store, "renamed"), 1);
    }

    #[test]
    fn preserve_rejects_content_and_indexed_records() {
        let (_dir, store) = open_store();
        let seed = record(
            "/data/a.txt",
            "a.txt",
            10,
            100,
            Some("alpha stale"),
            true,
            7,
        );
        store.upsert_file(&seed).expect("seed");
        let before = scalar::<i64>(
            &store,
            "SELECT indexed_at FROM files WHERE path = ?1",
            "/data/a.txt",
        );

        let content_err = store
            .upsert_file_policy(
                &record("/data/a.txt", "a.txt", 11, 101, Some("new"), false, 1),
                ContentPolicy::Preserve,
            )
            .expect_err("content must be rejected");
        assert!(matches!(
            content_err,
            UpsertError::PreserveRequiresMetadataOnly
        ));

        let indexed_err = store
            .upsert_file_policy(
                &record("/data/a.txt", "a.txt", 11, 101, None, true, 1),
                ContentPolicy::Preserve,
            )
            .expect_err("indexed record must be rejected");
        assert!(matches!(
            indexed_err,
            UpsertError::PreserveRequiresMetadataOnly
        ));

        assert_eq!(
            scalar::<i64>(
                &store,
                "SELECT indexed_at FROM files WHERE path = ?1",
                "/data/a.txt"
            ),
            before
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM texts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
        assert_eq!(match_count(&store, "new"), 0);
    }

    #[test]
    fn preserve_default_still_purges() {
        let (_dir, store) = open_store();
        let seed = record(
            "/data/a.txt",
            "a.txt",
            10,
            100,
            Some("alpha stale"),
            true,
            7,
        );
        store.upsert_file(&seed).expect("seed");

        store
            .upsert_file(&record("/data/a.txt", "a.txt", 11, 101, None, false, 0))
            .expect("default replace");

        assert_eq!(count(&store, "texts", "/data/a.txt"), 0);
        assert!(!scalar::<bool>(
            &store,
            "SELECT content_indexed FROM files WHERE path = ?1",
            "/data/a.txt"
        ));
        assert_eq!(
            scalar::<u32>(
                &store,
                "SELECT extract_version FROM files WHERE path = ?1",
                "/data/a.txt"
            ),
            0
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            ""
        );
        assert_eq!(match_count(&store, "stale"), 0);
    }

    #[test]
    fn preserve_is_idempotent() {
        let (_dir, store) = open_store();
        let seed = record(
            "/data/a.txt",
            "a.txt",
            10,
            100,
            Some("alpha stale"),
            true,
            7,
        );
        store.upsert_file(&seed).expect("seed");
        let rec = record("/data/a.txt", "a.txt", 11, 200, None, false, 7);
        store
            .upsert_file_policy(&rec, ContentPolicy::Preserve)
            .expect("first preserve");

        let old_indexed_at = 1;
        store
            .connection()
            .execute(
                "UPDATE files SET indexed_at = ?1 WHERE path = ?2",
                params![old_indexed_at, "/data/a.txt"],
            )
            .expect("force old timestamp");

        store
            .upsert_file_policy(&rec, ContentPolicy::Preserve)
            .expect("second preserve");

        assert_eq!(
            scalar::<i64>(
                &store,
                "SELECT indexed_at FROM files WHERE path = ?1",
                "/data/a.txt"
            ),
            old_indexed_at
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM texts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
    }

    #[test]
    fn preserve_reconstructs_missing_fts_from_staged_text() {
        let (_dir, store) = open_store();
        let seed = record(
            "/data/a.txt",
            "a.txt",
            10,
            100,
            Some("alpha stale"),
            true,
            7,
        );
        store.upsert_file(&seed).expect("seed");
        store
            .connection()
            .execute(
                "DELETE FROM files_fts WHERE path = ?1",
                params!["/data/a.txt"],
            )
            .expect("delete fts");

        let rec = record("/data/a.txt", "renamed.txt", 20, 200, None, false, 7);
        store
            .upsert_file_policy(&rec, ContentPolicy::Preserve)
            .expect("preserve");

        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT name FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "renamed.txt"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM texts WHERE path = ?1",
                "/data/a.txt"
            ),
            "alpha stale"
        );
    }

    #[test]
    fn preserve_leaves_fts_content_when_texts_missing() {
        let (_dir, store) = open_store();
        store
            .upsert_file(&record("/data/a.txt", "a.txt", 10, 100, None, false, 0))
            .expect("seed metadata");
        store
            .connection()
            .execute(
                "DELETE FROM files_fts WHERE path = ?1",
                params!["/data/a.txt"],
            )
            .expect("delete fts");
        store
            .connection()
            .execute(
                "INSERT INTO files_fts(path, name, content) VALUES (?1, ?2, ?3)",
                params!["/data/a.txt", "a.txt", "orphan text"],
            )
            .expect("insert orphan fts");

        let rec = record("/data/a.txt", "renamed.txt", 20, 200, None, false, 0);
        store
            .upsert_file_policy(&rec, ContentPolicy::Preserve)
            .expect("preserve");

        assert_eq!(count(&store, "texts", "/data/a.txt"), 0);
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT name FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "renamed.txt"
        );
        assert_eq!(
            scalar::<String>(
                &store,
                "SELECT content FROM files_fts WHERE path = ?1",
                "/data/a.txt"
            ),
            "orphan text"
        );
    }

    #[test]
    fn upsert_in_tx_rolls_back_when_the_tx_is_dropped() {
        let (_dir, store) = open_store();
        let tx = store.transaction().expect("transaction");
        Store::upsert_file_in_tx(
            &tx,
            &record("/data/tx.txt", "tx.txt", 1, 1, Some("x"), true, 1),
        )
        .expect("upsert in tx");
        drop(tx);

        assert_eq!(count(&store, "files", "/data/tx.txt"), 0);
        assert_eq!(count(&store, "texts", "/data/tx.txt"), 0);
    }

    #[test]
    fn upsert_in_tx_commits_when_the_caller_commits() {
        let (_dir, store) = open_store();
        let tx = store.transaction().expect("transaction");
        Store::upsert_file_in_tx(
            &tx,
            &record("/data/tx.txt", "tx.txt", 1, 1, Some("x"), true, 1),
        )
        .expect("upsert in tx");
        tx.commit().expect("commit");

        assert_eq!(count(&store, "files", "/data/tx.txt"), 1);
        assert_eq!(count(&store, "texts", "/data/tx.txt"), 1);
    }

    #[test]
    fn prune_root_in_tx_removes_only_missing_rows() {
        let (_dir, store) = open_store();
        store
            .upsert_file(&record("/data/root/a.txt", "a.txt", 1, 1, None, false, 0))
            .expect("seed a");
        store
            .upsert_file(&record("/data/root/b.txt", "b.txt", 1, 1, None, false, 0))
            .expect("seed b");
        store
            .upsert_file(&record("/data/other/c.txt", "c.txt", 1, 1, None, false, 0))
            .expect("seed c");

        let tx = store.transaction().expect("transaction");
        let known: HashSet<String> = ["/data/root/a.txt".to_string()].into_iter().collect();
        let removed = Store::prune_root_in_tx(&tx, "/data/root", &known).expect("prune");
        tx.commit().expect("commit");

        assert_eq!(removed, 1);
        assert_eq!(count(&store, "files", "/data/root/a.txt"), 1);
        assert_eq!(count(&store, "files", "/data/root/b.txt"), 0);
        assert_eq!(count(&store, "files", "/data/other/c.txt"), 1);
    }

    #[test]
    fn prune_root_in_tx_rejects_empty_root() {
        let (_dir, store) = open_store();
        let tx = store.transaction().expect("transaction");
        let err = Store::prune_root_in_tx(&tx, "", &HashSet::new()).expect_err("empty root");
        assert!(matches!(err, rusqlite::Error::InvalidParameterName(_)));
    }

    #[test]
    fn prune_root_in_tx_handles_root_slash() {
        let (_dir, store) = open_store();
        store
            .upsert_file(&record("/a.txt", "a.txt", 1, 1, None, false, 0))
            .expect("seed a");
        store
            .upsert_file(&record("/b.txt", "b.txt", 1, 1, None, false, 0))
            .expect("seed b");

        let tx = store.transaction().expect("transaction");
        let known: HashSet<String> = ["/a.txt".to_string()].into_iter().collect();
        let removed = Store::prune_root_in_tx(&tx, "/", &known).expect("prune");
        tx.commit().expect("commit");

        assert_eq!(removed, 1);
        assert_eq!(count(&store, "files", "/a.txt"), 1);
        assert_eq!(count(&store, "files", "/b.txt"), 0);
    }

    #[test]
    fn open_rejects_a_newer_schema() {
        let (dir, store) = open_store();
        store
            .connection()
            .execute_batch("PRAGMA user_version = 4")
            .expect("bump version");
        drop(store);

        let err = match open(&dir.path().join("index.db")) {
            Ok(_) => panic!("newer schema was accepted"),
            Err(err) => err,
        };
        assert!(
            err.to_string().contains("newer than this build"),
            "unexpected error: {err}"
        );
        let version: i32 = Connection::open(dir.path().join("index.db"))
            .expect("raw open")
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, SCHEMA_VERSION + 1);
    }

    #[test]
    fn open_backs_up_before_migrating() {
        let dir = TempDir::new().expect("temp dir");
        let db = dir.path().join("index.db");
        {
            let conn = Connection::open(&db).expect("raw open");
            conn.execute_batch(SCHEMA).expect("v1 schema");
            conn.pragma_update(None, "user_version", 1)
                .expect("v1 version");
            conn.execute(
                "INSERT INTO files(path, name, ext, size_bytes, mtime_ns, kind, \
                 content_indexed, extract_version, status, indexed_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 0, 'indexed', 0)",
                params!["/old/a.txt", "a.txt", "txt", 1, 1, "file"],
            )
            .expect("insert old row");
        }

        let store = open(&db).expect("open migrated");
        assert_eq!(count(&store, "files", "/old/a.txt"), 1);

        let backup = dir.path().join("index.db.bak");
        assert!(backup.exists(), "backup missing");
        let raw = Connection::open(&backup).expect("open backup");
        let version: i32 = raw
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("backup version");
        assert_eq!(version, 1);
        let old: i64 = raw
            .query_row(
                "SELECT count(*) FROM files WHERE path = ?1",
                params!["/old/a.txt"],
                |row| row.get(0),
            )
            .expect("backup row");
        assert_eq!(old, 1);
    }

    #[test]
    fn quarantine_restores_the_backup_when_migration_fails() {
        let dir = TempDir::new().expect("temp dir");
        let db = dir.path().join("index.db");
        {
            let conn = Connection::open(&db).expect("raw open");
            conn.pragma_update(None, "user_version", 1)
                .expect("v1 version");
            conn.execute("CREATE VIEW files(path) AS SELECT 1", [])
                .expect("conflicting view");
        }

        let err = match open(&db) {
            Ok(_) => panic!("corrupt schema should fail"),
            Err(err) => err,
        };
        assert!(!err.to_string().is_empty());

        let failed: Vec<_> = fs::read_dir(dir.path())
            .expect("read dir")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".db.failed."))
            .collect();
        assert_eq!(failed.len(), 1, "expected one quarantined copy");

        let raw = Connection::open(&db).expect("open restored");
        let version: i32 = raw
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, 1);
        let views: i64 = raw
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'view' AND name = 'files'",
                [],
                |row| row.get(0),
            )
            .expect("view count");
        assert_eq!(views, 1);
    }
}

#[cfg(test)]
mod curated_api_tests {
    use super::*;
    use crate::query::parse_query;
    use tempfile::TempDir;

    fn open_store() -> (TempDir, Store) {
        let dir = TempDir::new().expect("temp dir");
        let store = open(&dir.path().join("index.db")).expect("open store");
        (dir, store)
    }

    fn record(path: &str) -> FileRecord {
        FileRecord {
            path: path.to_string(),
            name: "a.txt".to_string(),
            ext: Some("txt".to_string()),
            size_bytes: 10,
            mtime_ns: 100,
            kind: "file".to_string(),
            content_indexed: false,
            extract_version: 7,
            status: "indexed".to_string(),
            content: None,
        }
    }

    fn full_record(
        path: &str,
        name: &str,
        size: u64,
        mtime: i64,
        content: Option<&str>,
        content_indexed: bool,
        extract_version: u32,
    ) -> FileRecord {
        FileRecord {
            path: path.to_string(),
            name: name.to_string(),
            ext: Some("txt".to_string()),
            size_bytes: size,
            mtime_ns: mtime,
            kind: "file".to_string(),
            content_indexed,
            extract_version,
            status: "indexed".to_string(),
            content: content.map(str::to_string),
        }
    }

    #[test]
    fn query_newest_caps_huge_limit() {
        let (_dir, store) = open_store();
        let mut records = Vec::new();
        for index in 0..MAX_NEWEST_LIMIT + 5 {
            records.push(full_record(
                &format!("/d/{index:04}.txt"),
                &format!("{index:04}.txt"),
                1,
                index as i64,
                None,
                false,
                0,
            ));
        }
        for entry in &records {
            store.upsert_file(entry).expect("upsert");
        }

        let got = store.query_newest(usize::MAX).expect("query_newest max");
        assert_eq!(got.len(), MAX_NEWEST_LIMIT);
        assert_eq!(got[0].mtime_ns, (MAX_NEWEST_LIMIT + 4) as i64);
        assert_eq!(got.last().expect("last").mtime_ns, 5);
    }

    #[test]
    fn query_paged_zero_limit_is_empty_and_validates_filters() {
        let (_dir, store) = open_store();
        store
            .upsert_file(&full_record(
                "/data/a.txt",
                "a.txt",
                10,
                100,
                None,
                false,
                0,
            ))
            .expect("seed");

        let query = parse_query("type:txt").expect("parse");
        let (page, has_more) = store.query_paged(&query, 0, 0).expect("zero page");
        assert!(page.is_empty());
        assert!(!has_more);

        let invalid = Query {
            parts: vec![QueryPart::Size(">9223372036854775807gb".to_string())],
        };
        assert!(store.query_paged(&invalid, 0, 0).is_err());
    }

    #[test]
    fn query_paged_rejects_i64_overflow_bounds() {
        let (_dir, store) = open_store();
        let query = parse_query("type:txt").expect("parse");
        assert!(store.query_paged(&query, usize::MAX, 0).is_err());
        assert!(store.query_paged(&query, 1, usize::MAX).is_err());
        assert!(store.query_paged(&query, usize::MAX, usize::MAX).is_err());
    }

    #[test]
    fn record_matches_filters_applies_type_size_and_date() {
        let matching = full_record(
            "/data/a.txt",
            "a.txt",
            2048,
            1_700_000_000_000_000_000,
            None,
            false,
            0,
        );
        let query = parse_query("type:txt size:>1kb date:>2023-01-01").expect("parse");
        assert!(record_matches_filters(&matching, &query));

        let wrong_type = {
            let mut record = matching.clone();
            record.ext = Some("pdf".to_string());
            record
        };
        assert!(!record_matches_filters(&wrong_type, &query));

        let small = full_record(
            "/data/b.txt",
            "b.txt",
            100,
            1_700_000_000_000_000_000,
            None,
            false,
            0,
        );
        assert!(!record_matches_filters(&small, &query));

        let old = full_record(
            "/data/c.txt",
            "c.txt",
            2048,
            1_600_000_000_000_000_000,
            None,
            false,
            0,
        );
        assert!(!record_matches_filters(&old, &query));
    }

    #[test]
    fn curated_settings_round_trip_in_one_transaction() {
        let (_dir, store) = open_store();
        assert!(store.load_settings().expect("empty settings").is_empty());

        store.save_settings(true, "dark").expect("save settings");
        assert_eq!(
            store.load_settings().expect("load settings"),
            vec![
                ("compact".to_string(), "true".to_string()),
                ("theme".to_string(), "dark".to_string()),
            ]
        );

        store
            .save_settings(false, "light")
            .expect("update settings");
        assert_eq!(
            store.load_settings().expect("load settings"),
            vec![
                ("compact".to_string(), "false".to_string()),
                ("theme".to_string(), "light".to_string()),
            ]
        );
    }

    #[test]
    fn settings_write_rolls_back_both_rows() {
        let (_dir, store) = open_store();
        store.save_settings(true, "dark").expect("seed settings");
        store
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_theme BEFORE UPDATE OF value ON settings
                 WHEN NEW.key = 'theme'
                 BEGIN SELECT RAISE(ABORT, 'boom'); END;",
            )
            .expect("create trigger");

        let err = store
            .save_settings(false, "light")
            .expect_err("reject update");
        assert!(!err.to_string().is_empty());
        assert_eq!(
            store.load_settings().expect("load settings"),
            vec![
                ("compact".to_string(), "true".to_string()),
                ("theme".to_string(), "dark".to_string()),
            ]
        );
    }

    #[test]
    fn is_indexed_reflects_the_files_table() {
        let (_dir, store) = open_store();
        assert!(!store.is_indexed("/data/a.txt").expect("missing path"));

        store.upsert_file(&record("/data/a.txt")).expect("insert");
        assert!(store.is_indexed("/data/a.txt").expect("indexed path"));
        assert!(!store.is_indexed("/data/missing.txt").expect("missing path"));
    }
}

#[cfg(test)]
mod checkpoint_migration_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn migration_adds_structured_fields_and_backfills_the_legacy_cursor() {
        let dir = TempDir::new().expect("temp dir");
        let db = dir.path().join("index.db");
        {
            let conn = Connection::open(&db).expect("raw open");
            conn.execute_batch(SCHEMA).expect("v1 schema");
            conn.pragma_update(None, "user_version", 1)
                .expect("v1 version");
            conn.execute(
                "INSERT INTO checkpoint(root, cursor, updated_at) VALUES (?1, ?2, ?3)",
                params!["/root", "2\u{1f}abcd", 1],
            )
            .expect("insert legacy checkpoint");
            conn.execute(
                "INSERT INTO checkpoint(root, cursor, updated_at) VALUES (?1, ?2, ?3)",
                params!["/bad-root", "not-a-cursor", 2],
            )
            .expect("insert malformed legacy checkpoint");
        }

        let store = open(&db).expect("open migrated");
        let columns: Vec<String> = store
            .connection()
            .prepare("PRAGMA table_info(checkpoint)")
            .expect("prepare pragma")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect columns");
        for column in ["committed", "prefix_fingerprint", "complete", "batch_size"] {
            assert!(
                columns.iter().any(|name| name == column),
                "missing {column}"
            );
        }

        let (committed, fingerprint, complete, batch_size): (i64, String, i64, i64) = store
            .connection()
            .query_row(
                "SELECT committed, prefix_fingerprint, complete, batch_size \
                 FROM checkpoint WHERE root = ?1",
                params!["/root"],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("read migrated checkpoint");
        assert_eq!(committed, 2);
        assert_eq!(fingerprint, "abcd");
        assert_eq!(complete, 0);
        assert_eq!(batch_size, 0);

        let (committed, fingerprint): (i64, String) = store
            .connection()
            .query_row(
                "SELECT committed, prefix_fingerprint FROM checkpoint WHERE root = ?1",
                params!["/bad-root"],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read malformed legacy checkpoint");
        assert_eq!(committed, 0);
        assert_eq!(fingerprint, "");
    }
}
