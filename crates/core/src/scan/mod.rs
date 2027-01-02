//! Recursive file scanning.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use rusqlite::{params, params_from_iter};

use crate::fingerprint::fingerprint_key;
use crate::logging::{self, ErrorKind};
use crate::store::{Checkpoint, FileRecord, Store};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOptions {
    pub root: PathBuf,
    pub max_depth: usize,
    pub max_files: usize,
    pub exclusions: Vec<PathBuf>,
}

impl ScanOptions {
    pub fn new(root: PathBuf, max_depth: usize, max_files: usize) -> Self {
        Self {
            root,
            max_depth,
            max_files,
            exclusions: Vec::new(),
        }
    }

    pub fn exclude(&mut self, path: impl Into<PathBuf>) {
        self.exclusions.push(path.into());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub ext: Option<String>,
    pub size_bytes: u64,
    pub mtime_ns: i64,
    pub kind: String,
}

impl FileEntry {
    pub fn from_metadata(path: PathBuf, meta: &fs::Metadata) -> io::Result<Self> {
        let canonical = PathBuf::from(fingerprint_key(&path.to_string_lossy()));
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?
            .to_string_lossy()
            .into_owned();
        let ext = path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned());
        let mtime_ns = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_err(|_| io::Error::other("mtime precedes the UNIX epoch"))?
            .as_nanos();

        Ok(Self {
            path: canonical,
            name,
            ext,
            size_bytes: meta.len(),
            mtime_ns: mtime_ns.min(i64::MAX as u128) as i64,
            kind: kind_for(&path).to_string(),
        })
    }
}

fn kind_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" => "image",
        "pdf" => "pdf",
        "doc" | "docx" => "document",
        "xls" | "xlsx" => "spreadsheet",
        "ppt" | "pptx" => "presentation",
        "txt" | "md" | "json" | "yaml" | "yml" | "toml" | "csv" | "log" => "text",
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "cpp" | "cs" | "rb"
        | "php" | "html" | "css" | "sh" | "sql" | "xml" => "code",
        _ => "binary",
    }
}

/// Returns every regular file under `root`, sorted by path.
///
/// Symlinks are skipped, not followed, including a symlinked root: a root
/// that is a symbolic link is rejected with `InvalidInput` instead of being
/// scanned. The root is depth 0 and a file directly inside it is depth 1,
/// so `max_depth` 0 returns no files and 1 returns the root's direct files.
/// Filesystem errors propagate to the caller; a missing root is an error,
/// not an empty result.
pub fn scan_files(root: &Path, max_depth: usize) -> io::Result<Vec<PathBuf>> {
    let options = ScanOptions::new(root.to_path_buf(), max_depth, usize::MAX);
    Ok(scan_options(&options)?
        .into_iter()
        .map(|entry| entry.path)
        .collect())
}

pub fn scan_options(options: &ScanOptions) -> io::Result<Vec<FileEntry>> {
    let started = Instant::now();
    match scan_inner(options) {
        Ok(outcome) => Ok(outcome.entries),
        Err(err) => {
            log_scan_failure(options, &err, started);
            Err(err)
        }
    }
}

/// Scan a root and report whether the walk covered it completely.
///
/// `complete` is false when a subdirectory was below `max_depth` and was not
/// descended, or when `max_depth` is zero. Callers must not prune on an
/// incomplete scan. Filesystem errors are returned as errors, not as an
/// incomplete result.
pub fn scan_root(options: &ScanOptions) -> io::Result<ScanOutcome> {
    let started = Instant::now();
    match scan_inner(options) {
        Ok(outcome) => Ok(outcome),
        Err(err) => {
            log_scan_failure(options, &err, started);
            Err(err)
        }
    }
}

fn log_scan_failure(options: &ScanOptions, err: &io::Error, started: Instant) {
    let phase = if err.kind() == io::ErrorKind::InvalidInput
        && err.to_string() == "scan file limit exceeded"
    {
        "max_files"
    } else {
        "scan"
    };
    logging::emit(&logging::failure(
        "scan",
        phase,
        ErrorKind::from_io(err),
        Some(&options.root),
        None,
        None,
        started.elapsed().as_millis() as u64,
    ));
}

fn scan_inner(options: &ScanOptions) -> io::Result<ScanOutcome> {
    let meta = fs::symlink_metadata(&options.root)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "root must not be a symbolic link",
        ));
    }
    if !meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "root must be a directory",
        ));
    }
    if options.max_files == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "max_files must be greater than zero",
        ));
    }

    let exclusions: Vec<PathBuf> = options
        .exclusions
        .iter()
        .map(|path| {
            if path.is_absolute() {
                path.clone()
            } else {
                options.root.join(path)
            }
        })
        .collect();

    let mut files = Vec::new();
    let mut truncated = false;
    walk(
        &options.root,
        0,
        options.max_depth,
        &exclusions,
        options.max_files,
        &mut files,
        &mut truncated,
    )?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ScanOutcome {
        entries: files,
        complete: !truncated,
        truncation: truncated.then_some(ScanTruncation::MaxDepth),
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub entries: usize,
    pub upserts: usize,
    pub removals: usize,
    pub unchanged: usize,
}

/// Why a scan stopped before covering the full root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanTruncation {
    /// A subdirectory was below `max_depth` and was not descended.
    MaxDepth,
}

/// A scan with an explicit completeness flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOutcome {
    pub entries: Vec<FileEntry>,
    pub complete: bool,
    pub truncation: Option<ScanTruncation>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ResumeStats {
    pub entries: usize,
    pub upserts: usize,
    pub removals: usize,
    pub unchanged: usize,
    pub resumed_from: usize,
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn root_prefix(root_key: &str) -> Option<String> {
    if root_key.is_empty() {
        return None;
    }
    Some(if root_key == "/" {
        "/".to_string()
    } else {
        like_escape(&format!("{root_key}/"))
    })
}

fn remove_missing(
    store: &Store,
    root_key: &str,
    known: &HashSet<String>,
) -> rusqlite::Result<usize> {
    let prefix = root_prefix(root_key).ok_or_else(|| {
        rusqlite::Error::InvalidParameterName("root key must not be empty".to_string())
    })?;
    let mut statement = store
        .connection()
        .prepare("SELECT path FROM files WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'")?;
    let existing: Vec<String> = statement
        .query_map(params![root_key, format!("{prefix}%")], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    drop(statement);

    let mut removed = 0;
    for path in existing {
        if !known.contains(&path) {
            store.remove_file(&path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn upsert_entry(store: &Store, entry: &FileEntry) -> rusqlite::Result<()> {
    let record = FileRecord {
        path: entry.path.to_string_lossy().into_owned(),
        name: entry.name.clone(),
        ext: entry.ext.clone(),
        size_bytes: entry.size_bytes,
        mtime_ns: entry.mtime_ns,
        kind: entry.kind.clone(),
        content_indexed: false,
        extract_version: 0,
        status: "indexed".into(),
        content: None,
    };
    store.upsert_file(&record)
}

/// Sync a scanned tree into the store, scoped to `root`.
///
/// Every entry is upserted metadata-only, so text stays out of the index.
/// Rows under `root` that the scan no longer reports are removed, which makes
/// a second unchanged scan a no-op and a deleted file disappear. Counts are
/// reported honestly: `upserts` counts rows whose stored signature changed,
/// `unchanged` counts rows the scan re-saw with identical metadata, and
/// `removals` counts rows deleted. A scan with an empty root removes that
/// root's rows, so callers must pass a real scan, not an empty guess. Files
/// excluded from the scan are not in `entries`, so their rows are removed:
/// exclusion prunes, it does not preserve.
pub fn sync_scan(store: &Store, root: &Path, entries: &[FileEntry]) -> rusqlite::Result<SyncStats> {
    let started = Instant::now();
    match sync_scan_inner(store, root, entries, true) {
        Ok(stats) => Ok(stats),
        Err(err) => {
            logging::emit(&logging::failure(
                "sync",
                "sync_scan",
                ErrorKind::from_rusqlite(&err),
                Some(root),
                None,
                None,
                started.elapsed().as_millis() as u64,
            ));
            Err(err)
        }
    }
}

/// Sync a scan and prune only when the scan is complete.
///
/// An incomplete scan upserts the entries it saw and removes nothing. This
/// keeps a truncated or aborted scan from deleting rows it never observed.
pub fn sync_scan_complete(
    store: &Store,
    root: &Path,
    entries: &[FileEntry],
    complete: bool,
) -> rusqlite::Result<SyncStats> {
    let started = Instant::now();
    match sync_scan_inner(store, root, entries, complete) {
        Ok(stats) => Ok(stats),
        Err(err) => {
            logging::emit(&logging::failure(
                "sync",
                "sync_scan_complete",
                ErrorKind::from_rusqlite(&err),
                Some(root),
                None,
                None,
                started.elapsed().as_millis() as u64,
            ));
            Err(err)
        }
    }
}

fn sync_scan_inner(
    store: &Store,
    root: &Path,
    entries: &[FileEntry],
    prune: bool,
) -> rusqlite::Result<SyncStats> {
    let root_key = fingerprint_key(&root.to_string_lossy());
    let known: HashSet<String> = entries
        .iter()
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .collect();

    let before = file_signatures(store, &known)?;

    for entry in entries {
        upsert_entry(store, entry)?;
    }

    let after = file_signatures(store, &known)?;
    let mut stats = SyncStats {
        entries: entries.len(),
        ..SyncStats::default()
    };
    for path in &known {
        match (before.get(path), after.get(path)) {
            (Some(old), Some(new)) if old == new => stats.unchanged += 1,
            _ => stats.upserts += 1,
        }
    }

    if prune {
        stats.removals = remove_missing(store, &root_key, &known)?;
    }

    Ok(stats)
}

fn entries_fingerprint(entries: &[FileEntry]) -> u64 {
    let mut hash = FNV_OFFSET;
    for entry in entries {
        let fields = [
            entry.path.to_string_lossy().into_owned(),
            entry.name.clone(),
            entry.ext.clone().unwrap_or_default(),
            entry.kind.clone(),
        ];
        for field in fields {
            for byte in field.as_bytes() {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
        }
        hash ^= entry.size_bytes;
        hash = hash.wrapping_mul(FNV_PRIME);
        hash ^= entry.mtime_ns as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Build the checkpoint for the first `committed` entries.
///
/// # Panics
///
/// Panics when `committed` exceeds `entries.len()`.
pub fn checkpoint_for(
    root: &str,
    entries: &[FileEntry],
    committed: usize,
    batch_size: usize,
) -> Checkpoint {
    Checkpoint {
        root: root.to_string(),
        committed,
        prefix_fingerprint: format!("{:x}", entries_fingerprint(&entries[..committed])),
        complete: committed == entries.len(),
        batch_size,
        updated_at: 0,
    }
}

fn resume_from(entries: &[FileEntry], checkpoint: &Checkpoint) -> Option<usize> {
    if checkpoint.committed == 0 || checkpoint.committed > entries.len() {
        return None;
    }
    let expected = format!(
        "{:x}",
        entries_fingerprint(&entries[..checkpoint.committed])
    );
    (checkpoint.prefix_fingerprint == expected).then_some(checkpoint.committed)
}

pub fn sync_scan_resumable(
    store: &Store,
    root: &Path,
    entries: &[FileEntry],
    batch_size: usize,
) -> rusqlite::Result<ResumeStats> {
    let started = Instant::now();
    match sync_scan_resumable_inner(store, root, entries, batch_size) {
        Ok(stats) => Ok(stats),
        Err(err) => {
            logging::emit(&logging::failure(
                "sync",
                "sync_scan_resumable",
                ErrorKind::from_rusqlite(&err),
                Some(root),
                None,
                None,
                started.elapsed().as_millis() as u64,
            ));
            Err(err)
        }
    }
}

fn sync_scan_resumable_inner(
    store: &Store,
    root: &Path,
    entries: &[FileEntry],
    batch_size: usize,
) -> rusqlite::Result<ResumeStats> {
    if batch_size == 0 {
        return Err(rusqlite::Error::InvalidParameterName(
            "batch size must be greater than zero".to_string(),
        ));
    }

    let root_key = fingerprint_key(&root.to_string_lossy());
    let known: HashSet<String> = entries
        .iter()
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .collect();
    let checkpoint = store.get_checkpoint(&root_key)?;
    let start = checkpoint
        .as_ref()
        .and_then(|value| resume_from(entries, value))
        .unwrap_or(0);

    let mut stats = ResumeStats {
        entries: entries.len(),
        resumed_from: start,
        ..ResumeStats::default()
    };

    let before = indexed_at_map(store, &known)?;
    let mut index = start;
    while index < entries.len() {
        let end = (index + batch_size).min(entries.len());
        for entry in &entries[index..end] {
            upsert_entry(store, entry)?;
        }
        index = end;
        store.save_checkpoint(&checkpoint_for(&root_key, entries, index, batch_size))?;
    }
    let after = indexed_at_map(store, &known)?;

    for entry in &entries[start..] {
        let path = entry.path.to_string_lossy().into_owned();
        match (before.get(&path), after.get(&path)) {
            (Some(old), Some(new)) if old == new => stats.unchanged += 1,
            _ => stats.upserts += 1,
        }
    }

    stats.removals = remove_missing(store, &root_key, &known)?;
    store.clear_checkpoint(&root_key)?;
    Ok(stats)
}

const INDEXED_AT_CHUNK: usize = 1000;

fn indexed_at_map(
    store: &Store,
    paths: &HashSet<String>,
) -> rusqlite::Result<HashMap<String, i64>> {
    let mut map = HashMap::new();
    if paths.is_empty() {
        return Ok(map);
    }
    for chunk in paths.iter().collect::<Vec<_>>().chunks(INDEXED_AT_CHUNK) {
        let placeholders = chunk.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!("SELECT path, indexed_at FROM files WHERE path IN ({placeholders})");
        let mut statement = store.connection().prepare(&sql)?;
        let rows = statement.query_map(
            params_from_iter(chunk.iter().map(|path| path.as_str())),
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )?;
        for row in rows {
            let (path, indexed_at) = row?;
            map.insert(path, indexed_at);
        }
    }
    Ok(map)
}

/// The indexed fields that decide whether a file needs an upsert.
type FileSignature = (String, Option<String>, i64, i64, String, bool, u32, String);

/// Read the indexed signature of every path, in chunks.
///
/// Comparison uses the full stored row, not `indexed_at`: `indexed_at` has
/// millisecond granularity, so a same-millisecond metadata change would
/// otherwise be counted as unchanged. Chunking keeps the `IN` list under
/// SQLite's variable limit (32,766 by default) for large roots.
fn file_signatures(
    store: &Store,
    paths: &HashSet<String>,
) -> rusqlite::Result<HashMap<String, FileSignature>> {
    let mut signatures = HashMap::new();
    if paths.is_empty() {
        return Ok(signatures);
    }

    const CHUNK_SIZE: usize = 1000;
    for chunk in paths.iter().collect::<Vec<_>>().chunks(CHUNK_SIZE) {
        let placeholders = chunk.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT path, name, ext, size_bytes, mtime_ns, kind, content_indexed, \
             extract_version, status \
             FROM files WHERE path IN ({placeholders})"
        );
        let mut statement = store.connection().prepare(&sql)?;
        let rows = statement.query_map(
            params_from_iter(chunk.iter().map(|path| path.as_str())),
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, bool>(6)?,
                    row.get::<_, u32>(7)?,
                    row.get::<_, String>(8)?,
                ))
            },
        )?;
        for row in rows {
            let (path, name, ext, size, mtime, kind, content_indexed, extract_version, status) =
                row?;
            signatures.insert(
                path,
                (
                    name,
                    ext,
                    size,
                    mtime,
                    kind,
                    content_indexed,
                    extract_version,
                    status,
                ),
            );
        }
    }

    Ok(signatures)
}

fn like_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn walk(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    exclusions: &[PathBuf],
    max_files: usize,
    files: &mut Vec<FileEntry>,
    truncated: &mut bool,
) -> io::Result<()> {
    if max_depth == 0 {
        // A zero-depth scan covers nothing. Mark it incomplete even when the
        // root has no subdirectories so callers cannot prune on it.
        *truncated = true;
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let path = entry.path();
        if is_excluded(&path, exclusions) {
            continue;
        }
        if meta.is_dir() {
            if depth + 1 < max_depth {
                walk(
                    &path,
                    depth + 1,
                    max_depth,
                    exclusions,
                    max_files,
                    files,
                    truncated,
                )?;
            } else {
                *truncated = true;
            }
        } else if meta.is_file() && depth < max_depth {
            if files.len() >= max_files {
                return Err(file_limit_error());
            }
            files.push(FileEntry::from_metadata(path, &meta)?);
        }
    }
    Ok(())
}

fn is_excluded(path: &Path, exclusions: &[PathBuf]) -> bool {
    let key = fingerprint_key(&path.to_string_lossy());
    exclusions.iter().any(|excluded| {
        let excluded_key = fingerprint_key(&excluded.to_string_lossy());
        key == excluded_key || key.starts_with(&format!("{excluded_key}/"))
    })
}

fn file_limit_error() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "scan file limit exceeded")
}

#[cfg(test)]
mod scope_tests {
    use super::*;
    use crate::fingerprint::fingerprint_key;
    use tempfile::TempDir;

    fn open_store() -> (TempDir, Store) {
        let dir = TempDir::new().expect("temp dir");
        let store = crate::store::open(&dir.path().join("index.db")).expect("open store");
        (dir, store)
    }

    fn write(path: &Path, body: &str) {
        fs::write(path, body).expect("write fixture");
    }

    fn scan(root: &Path, max_depth: usize) -> ScanOutcome {
        scan_root(&ScanOptions::new(root.to_path_buf(), max_depth, 1000)).expect("scan")
    }

    fn key(path: &Path) -> String {
        fingerprint_key(&path.to_string_lossy())
    }

    fn exists(store: &Store, path: &Path) -> bool {
        let key = key(path);
        let count: i64 = store
            .connection()
            .query_row(
                "SELECT count(*) FROM files WHERE path = ?1",
                params![key],
                |row| row.get(0),
            )
            .expect("count file");
        count == 1
    }

    fn sync_complete(store: &Store, root: &Path, entries: &[FileEntry]) {
        sync_scan_complete(store, root, entries, true).expect("complete sync");
    }

    #[test]
    fn indexed_at_lookup_reads_every_chunk() {
        let (_dir, store) = open_store();
        let paths: HashSet<String> = (0..INDEXED_AT_CHUNK * 2 + 5)
            .map(|index| format!("/bulk/f{index:05}.txt"))
            .collect();
        {
            let tx = store.connection().unchecked_transaction().expect("tx");
            {
                let mut statement = tx
                    .prepare(
                        "INSERT INTO files(path, name, ext, size_bytes, mtime_ns, kind, \
                         content_indexed, extract_version, status, indexed_at) \
                         VALUES (?1, ?2, 'txt', 0, 0, 'text', 0, 0, 'indexed', 0)",
                    )
                    .expect("prepare insert");
                for path in &paths {
                    statement
                        .execute(params![path, path])
                        .expect("insert bulk path");
                }
            }
            tx.commit().expect("commit seed");
        }

        let map = indexed_at_map(&store, &paths).expect("chunked lookup");
        assert_eq!(map.len(), paths.len());
    }

    #[test]
    fn root_prefix_handles_root_slash_and_empty() {
        assert_eq!(root_prefix("/").as_deref(), Some("/"));
        assert_eq!(root_prefix("/data/root").as_deref(), Some("/data/root/"));
        assert_eq!(root_prefix(""), None);
    }

    #[test]
    fn empty_root_key_is_rejected() {
        let (_dir, store) = open_store();
        let err = sync_scan_complete(&store, Path::new(""), &[], true).expect_err("empty root");
        assert!(matches!(err, rusqlite::Error::InvalidParameterName(_)));
    }

    #[test]
    fn depth_truncated_scan_does_not_prune() {
        let (dir, store) = open_store();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("sub")).expect("mkdir sub");
        write(&root.join("a.txt"), "a");
        write(&root.join("sub").join("b.txt"), "b");

        sync_complete(&store, &root, &scan(&root, 5).entries);
        assert!(exists(&store, &root.join("a.txt")));
        assert!(exists(&store, &root.join("sub").join("b.txt")));

        let shallow = scan(&root, 1);
        assert!(!shallow.complete);
        assert_eq!(shallow.truncation, Some(ScanTruncation::MaxDepth));
        let a_key = key(&root.join("a.txt"));
        let b_key = key(&root.join("sub").join("b.txt"));
        assert!(shallow.entries.iter().any(|entry| entry.path == a_key));
        assert!(!shallow.entries.iter().any(|entry| entry.path == b_key));

        sync_scan_complete(&store, &root, &shallow.entries, false).expect("incomplete sync");
        assert!(exists(&store, &root.join("a.txt")));
        assert!(exists(&store, &root.join("sub").join("b.txt")));
    }

    #[test]
    fn zero_depth_scan_is_incomplete_and_does_not_prune() {
        let (dir, store) = open_store();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("sub")).expect("mkdir sub");
        write(&root.join("a.txt"), "a");
        write(&root.join("sub").join("b.txt"), "b");

        sync_complete(&store, &root, &scan(&root, 5).entries);

        let zero = scan(&root, 0);
        assert!(!zero.complete);
        assert_eq!(zero.truncation, Some(ScanTruncation::MaxDepth));
        assert!(zero.entries.is_empty());

        sync_scan_complete(&store, &root, &zero.entries, false).expect("incomplete sync");
        assert!(exists(&store, &root.join("a.txt")));
        assert!(exists(&store, &root.join("sub").join("b.txt")));
    }

    #[test]
    fn zero_depth_flat_root_is_incomplete_and_does_not_prune() {
        let (dir, store) = open_store();
        let root = dir.path().join("root");
        fs::create_dir_all(&root).expect("mkdir root");
        write(&root.join("a.txt"), "a");
        sync_complete(&store, &root, &scan(&root, 5).entries);

        let zero = scan(&root, 0);
        assert!(!zero.complete);
        assert_eq!(zero.truncation, Some(ScanTruncation::MaxDepth));
        assert!(zero.entries.is_empty());

        sync_scan_complete(&store, &root, &zero.entries, false).expect("incomplete sync");
        assert!(exists(&store, &root.join("a.txt")));
    }

    #[test]
    fn complete_empty_root_prunes() {
        let (dir, store) = open_store();
        let root = dir.path().join("root");
        fs::create_dir_all(&root).expect("mkdir root");
        write(&root.join("a.txt"), "a");
        sync_complete(&store, &root, &scan(&root, 5).entries);
        assert!(exists(&store, &root.join("a.txt")));

        fs::remove_file(root.join("a.txt")).expect("remove file");
        let empty = scan(&root, 5);
        assert!(empty.complete);
        assert!(empty.entries.is_empty());
        sync_complete(&store, &root, &empty.entries);
        assert!(!exists(&store, &root.join("a.txt")));
    }

    #[test]
    fn complete_scan_prunes_deleted_nested_file() {
        let (dir, store) = open_store();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("sub")).expect("mkdir sub");
        write(&root.join("a.txt"), "a");
        write(&root.join("sub").join("b.txt"), "b");
        sync_complete(&store, &root, &scan(&root, 5).entries);

        fs::remove_file(root.join("sub").join("b.txt")).expect("remove nested file");
        sync_complete(&store, &root, &scan(&root, 5).entries);
        assert!(!exists(&store, &root.join("sub").join("b.txt")));
        assert!(exists(&store, &root.join("a.txt")));
    }

    #[test]
    fn sibling_root_is_not_pruned() {
        let (dir, store) = open_store();
        let root = dir.path().join("root");
        let sibling = dir.path().join("root2");
        fs::create_dir_all(&root).expect("mkdir root");
        fs::create_dir_all(&sibling).expect("mkdir sibling");
        write(&root.join("a.txt"), "a");
        write(&sibling.join("a.txt"), "sibling");

        sync_complete(&store, &root, &scan(&root, 5).entries);
        sync_complete(&store, &sibling, &scan(&sibling, 5).entries);

        fs::remove_file(root.join("a.txt")).expect("remove root file");
        sync_complete(&store, &root, &scan(&root, 5).entries);
        assert!(!exists(&store, &root.join("a.txt")));
        assert!(exists(&store, &sibling.join("a.txt")));
    }
}
