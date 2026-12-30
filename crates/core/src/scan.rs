//! Recursive file scanning.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::{params, params_from_iter};

use crate::fingerprint::fingerprint_key;
use crate::store::{FileRecord, Store};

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
    walk(
        &options.root,
        0,
        options.max_depth,
        &exclusions,
        options.max_files,
        &mut files,
    )?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub entries: usize,
    pub upserts: usize,
    pub removals: usize,
    pub unchanged: usize,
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

    let prefix = like_escape(&format!("{root_key}/"));
    let mut statement = store
        .connection()
        .prepare("SELECT path FROM files WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'")?;
    let existing: Vec<String> = statement
        .query_map(params![root_key, format!("{prefix}%")], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    drop(statement);

    for path in existing {
        if !known.contains(&path) {
            store.remove_file(&path)?;
            stats.removals += 1;
        }
    }

    Ok(stats)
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
) -> io::Result<()> {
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
            if depth < max_depth {
                walk(&path, depth + 1, max_depth, exclusions, max_files, files)?;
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
mod tests {
    use super::{scan_files, scan_options, sync_scan, FileEntry, ScanOptions};
    use crate::fingerprint::fingerprint_key;
    use crate::store::open;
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
        sync_scan(&store, &other, &scan_options(&other_options).expect("scan"))
            .expect("sync other");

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
        let stats =
            sync_scan(&store, &root, &scan_options(&options).expect("scan")).expect("second");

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
}
