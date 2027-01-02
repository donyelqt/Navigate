//! Organizer state and operations behind the desktop commands.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use navigate_core::fingerprint::fingerprint_key;
use navigate_core::logging::{self, ErrorKind};
use navigate_core::query::parse_query;
use navigate_core::scan::{scan_root, FileEntry, ScanOptions};
use navigate_core::search::search as core_search;
use navigate_core::store::{open, FileRecord, Store};
use serde::{Deserialize, Serialize};

/// Maximum length accepted for an index root path.
pub const MAX_ROOT_LEN: usize = 1024;
/// Maximum length accepted for a search query.
pub const MAX_QUERY_LEN: usize = 512;
/// Maximum length accepted for an indexed file path.
pub const MAX_PATH_LEN: usize = 1024;
/// Maximum directory depth used by the desktop index action.
pub const INDEX_MAX_DEPTH: usize = 12;
/// Maximum file count for one desktop index action.
pub const INDEX_MAX_FILES: usize = 100_000;
/// Number of entries written per progress update.
const INDEX_BATCH_SIZE: usize = 128;

/// Progress phase before any index work starts or after it finishes.
pub const PHASE_IDLE: &str = "idle";
/// Progress phase while the folder tree is being scanned.
pub const PHASE_SCANNING: &str = "scanning";
/// Progress phase while scanned entries are written to the store.
pub const PHASE_INDEXING: &str = "indexing";

/// One result row returned to the palette.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexedFile {
    pub id: u64,
    pub path: String,
    pub name: String,
    pub kind: String,
}

/// Result of one index action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexSummary {
    pub entries: usize,
    pub removals: usize,
}

/// Persisted palette settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub compact: bool,
    pub theme: String,
}

/// Partial settings update from the palette.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SettingsPatch {
    pub compact: Option<bool>,
    pub theme: Option<String>,
}

/// Current index progress, with an honest phase and last error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgressInfo {
    pub indexed: usize,
    pub total: usize,
    pub phase: String,
    pub error: Option<String>,
}

struct Organizer {
    store: Store,
    settings: Settings,
    progress: ProgressInfo,
}

/// Shared application state for the organizer commands.
#[derive(Clone)]
pub struct OrganizerState {
    inner: Arc<Mutex<Organizer>>,
}

impl OrganizerState {
    /// Open the store at `db_path` and load persisted settings.
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| "could not prepare the app data folder".to_string())?;
        }
        let store = open(db_path).map_err(|_| "could not open the index".to_string())?;
        let settings = load_settings(&store)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(Organizer {
                store,
                settings,
                progress: ProgressInfo {
                    indexed: 0,
                    total: 0,
                    phase: PHASE_IDLE.to_string(),
                    error: None,
                },
            })),
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Organizer>, String> {
        self.inner
            .lock()
            .map_err(|_| "organizer state is unavailable".to_string())
    }

    /// Return the current progress snapshot.
    pub fn get_progress(&self) -> Result<ProgressInfo, String> {
        Ok(self.lock()?.progress.clone())
    }

    /// Search indexed files using the core parser and FTS engine.
    pub fn search(&self, query: &str, kind: &str) -> Result<Vec<IndexedFile>, String> {
        let started = Instant::now();
        match self.search_inner(query, kind) {
            Ok(records) => Ok(records),
            Err(err) => {
                logging::emit(&logging::failure(
                    "organizer",
                    "search",
                    ErrorKind::from_text(&err),
                    None,
                    None,
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(err)
            }
        }
    }

    fn search_inner(&self, query: &str, kind: &str) -> Result<Vec<IndexedFile>, String> {
        if query.chars().count() > MAX_QUERY_LEN {
            return Err("search query is too long".to_string());
        }
        if !matches!(kind, "all" | "file" | "folder") {
            return Err("invalid kind filter".to_string());
        }
        if kind == "folder" {
            return Ok(Vec::new());
        }
        let parsed = parse_query(query).map_err(|_| "invalid search query".to_string())?;
        let organizer = self.lock()?;
        let result =
            core_search(&parsed, &organizer.store).map_err(|_| "search failed".to_string())?;
        Ok(to_indexed_files(result.records))
    }

    /// List all indexed files in deterministic path order.
    pub fn list(&self) -> Result<Vec<IndexedFile>, String> {
        self.search("", "all")
    }

    /// Return the stored settings.
    pub fn get_settings(&self) -> Result<Settings, String> {
        Ok(self.lock()?.settings.clone())
    }

    /// Validate and persist a partial settings update.
    pub fn update_settings(&self, patch: SettingsPatch) -> Result<Settings, String> {
        if let Some(theme) = &patch.theme {
            if theme != "light" && theme != "dark" {
                return Err("invalid theme".to_string());
            }
        }
        let mut organizer = self.lock()?;
        let mut next = organizer.settings.clone();
        if let Some(compact) = patch.compact {
            next.compact = compact;
        }
        if let Some(theme) = patch.theme {
            next.theme = theme;
        }
        persist_settings(&organizer.store, &next)?;
        organizer.settings = next.clone();
        Ok(next)
    }

    /// Scan a real folder and write metadata entries into the store.
    ///
    /// The progress phase moves from `scanning` to `indexing` only after the
    /// scan has counted real entries. `indexed` advances batch by batch, and
    /// `idle` with no error is set only after every entry and removal commits.
    pub fn index_folder(&self, root: &str) -> Result<IndexSummary, String> {
        let started = Instant::now();
        match self.index_folder_inner(root) {
            Ok(summary) => Ok(summary),
            Err(err) => {
                logging::emit(&logging::failure(
                    "organizer",
                    "index_folder",
                    ErrorKind::from_text(&err),
                    Some(Path::new(root)),
                    None,
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(err)
            }
        }
    }

    fn index_folder_inner(&self, root: &str) -> Result<IndexSummary, String> {
        let root_path = validate_root(root)?;
        self.begin_scan()?;

        let root_key = fingerprint_key(&root_path.to_string_lossy());
        let options = ScanOptions::new(root_path, INDEX_MAX_DEPTH, INDEX_MAX_FILES);
        let outcome = match scan_root(&options) {
            Ok(outcome) => outcome,
            Err(_) => {
                self.finish_with_error("could not scan folder");
                return Err("could not scan folder".to_string());
            }
        };
        if !outcome.complete {
            self.finish_with_error("scan incomplete");
            return Err("scan incomplete".to_string());
        }
        let entries = outcome.entries;
        let total = entries.len();
        if self.begin_indexing(total).is_err() {
            self.finish_with_error("organizer state is unavailable");
            return Err("organizer state is unavailable".to_string());
        }

        for chunk in entries.chunks(INDEX_BATCH_SIZE) {
            if self.index_chunk(chunk).is_err() {
                self.finish_with_error("indexing failed");
                return Err("indexing failed".to_string());
            }
        }

        match self.finish_index(&root_key, &entries, total) {
            Ok(removals) => Ok(IndexSummary {
                entries: total,
                removals,
            }),
            Err(_) => {
                self.finish_with_error("indexing failed");
                Err("indexing failed".to_string())
            }
        }
    }

    /// Open an indexed file with the operating system default action.
    pub fn open_file(&self, path: &str) -> Result<(), String> {
        let started = Instant::now();
        match self.open_file_inner(path) {
            Ok(()) => Ok(()),
            Err(err) => {
                logging::emit(&logging::failure(
                    "organizer",
                    "open_file",
                    ErrorKind::from_text(&err),
                    None,
                    Some(Path::new(path)),
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(err)
            }
        }
    }

    fn open_file_inner(&self, path: &str) -> Result<(), String> {
        let target = self.indexed_existing_path(path)?;
        if is_executable_target(&target) {
            return Err("opening executable files is not allowed".to_string());
        }
        launch_target(&target, LaunchAction::Open)
    }

    /// Reveal an indexed file in the operating system file manager.
    pub fn reveal_file(&self, path: &str) -> Result<(), String> {
        let started = Instant::now();
        match self.reveal_file_inner(path) {
            Ok(()) => Ok(()),
            Err(err) => {
                logging::emit(&logging::failure(
                    "organizer",
                    "reveal_file",
                    ErrorKind::from_text(&err),
                    None,
                    Some(Path::new(path)),
                    None,
                    started.elapsed().as_millis() as u64,
                ));
                Err(err)
            }
        }
    }

    fn reveal_file_inner(&self, path: &str) -> Result<(), String> {
        let target = self.indexed_existing_path(path)?;
        launch_target(&target, LaunchAction::Reveal)
    }

    fn begin_scan(&self) -> Result<(), String> {
        let mut organizer = self.lock()?;
        if organizer.progress.phase != PHASE_IDLE {
            return Err("index is already running".to_string());
        }
        organizer.progress = ProgressInfo {
            indexed: 0,
            total: 0,
            phase: PHASE_SCANNING.to_string(),
            error: None,
        };
        Ok(())
    }

    fn begin_indexing(&self, total: usize) -> Result<(), String> {
        let mut organizer = self.lock()?;
        organizer.progress = ProgressInfo {
            indexed: 0,
            total,
            phase: PHASE_INDEXING.to_string(),
            error: None,
        };
        Ok(())
    }

    fn index_chunk(&self, chunk: &[FileEntry]) -> Result<(), String> {
        let mut organizer = self.lock()?;
        for entry in chunk {
            let record = FileRecord {
                path: entry.path.to_string_lossy().into_owned(),
                name: entry.name.clone(),
                ext: entry.ext.clone(),
                size_bytes: entry.size_bytes,
                mtime_ns: entry.mtime_ns,
                kind: entry.kind.clone(),
                content_indexed: false,
                extract_version: 0,
                status: "indexed".to_string(),
                content: None,
            };
            organizer
                .store
                .upsert_file(&record)
                .map_err(|_| "indexing failed".to_string())?;
        }
        organizer.progress.indexed = organizer.progress.indexed.saturating_add(chunk.len());
        Ok(())
    }

    fn finish_index(
        &self,
        root_key: &str,
        entries: &[FileEntry],
        total: usize,
    ) -> Result<usize, String> {
        let mut organizer = self.lock()?;
        let removals = remove_missing(&organizer.store, root_key, entries)?;
        organizer.progress = ProgressInfo {
            indexed: total,
            total,
            phase: PHASE_IDLE.to_string(),
            error: None,
        };
        Ok(removals)
    }

    fn finish_with_error(&self, message: &str) {
        if let Ok(mut organizer) = self.lock() {
            organizer.progress.phase = PHASE_IDLE.to_string();
            organizer.progress.error = Some(message.to_string());
        }
    }

    fn indexed_existing_path(&self, path: &str) -> Result<PathBuf, String> {
        validate_path_input(path)?;
        let organizer = self.lock()?;
        let indexed: i64 = organizer
            .store
            .connection()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM files WHERE path = ?1)",
                [path],
                |row| row.get(0),
            )
            .map_err(|_| "could not check the index".to_string())?;
        if indexed == 0 {
            return Err("file is not indexed".to_string());
        }
        drop(organizer);
        let target = PathBuf::from(path);
        if !target.exists() {
            return Err("file is no longer available".to_string());
        }
        Ok(target)
    }
}

fn to_indexed_files(records: Vec<FileRecord>) -> Vec<IndexedFile> {
    records
        .into_iter()
        .enumerate()
        .map(|(index, record)| IndexedFile {
            id: index as u64 + 1,
            path: record.path,
            name: record.name,
            kind: "file".to_string(),
        })
        .collect()
}

fn validate_root(root: &str) -> Result<PathBuf, String> {
    let trimmed = root.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_ROOT_LEN || trimmed.contains('\0') {
        return Err("enter a valid folder path".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err("folder path must be absolute".to_string());
    }
    let metadata = fs::metadata(&path).map_err(|_| "folder does not exist".to_string())?;
    if !metadata.is_dir() {
        return Err("folder path is not a folder".to_string());
    }
    Ok(path)
}

fn validate_path_input(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > MAX_PATH_LEN || path.contains('\0') {
        return Err("invalid file path".to_string());
    }
    if !Path::new(path).is_absolute() {
        return Err("file path must be absolute".to_string());
    }
    Ok(())
}

fn organizer_root_prefix(root_key: &str) -> Result<String, String> {
    if root_key.is_empty() {
        return Err("invalid root key".to_string());
    }
    Ok(if root_key == "/" {
        "/".to_string()
    } else {
        like_escape(&format!("{root_key}/"))
    })
}

fn remove_missing(store: &Store, root_key: &str, entries: &[FileEntry]) -> Result<usize, String> {
    let known: HashSet<String> = entries
        .iter()
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .collect();
    let prefix = organizer_root_prefix(root_key)?;
    let mut statement = store
        .connection()
        .prepare("SELECT path FROM files WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'")
        .map_err(|_| "indexing failed".to_string())?;
    let pattern = format!("{prefix}%");
    let existing: Vec<String> = statement
        .query_map([root_key, pattern.as_str()], |row| row.get(0))
        .map_err(|_| "indexing failed".to_string())?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|_| "indexing failed".to_string())?;
    drop(statement);

    let mut removed = 0;
    for path in existing {
        if !known.contains(&path) {
            store
                .remove_file(&path)
                .map_err(|_| "indexing failed".to_string())?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn like_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn load_settings(store: &Store) -> Result<Settings, String> {
    let mut settings = Settings {
        compact: false,
        theme: "light".to_string(),
    };
    let mut statement = store
        .connection()
        .prepare("SELECT key, value FROM settings")
        .map_err(|_| "could not load settings".to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|_| "could not load settings".to_string())?;
    for row in rows {
        let (key, value) = row.map_err(|_| "could not load settings".to_string())?;
        match key.as_str() {
            "compact" => {
                if let Ok(compact) = value.parse::<bool>() {
                    settings.compact = compact;
                }
            }
            "theme" if value == "light" || value == "dark" => {
                settings.theme = value;
            }
            _ => {}
        }
    }
    Ok(settings)
}

fn persist_settings(store: &Store, settings: &Settings) -> Result<(), String> {
    let compact = if settings.compact { "true" } else { "false" };
    let tx = store
        .connection()
        .unchecked_transaction()
        .map_err(|_| "could not save settings".to_string())?;
    for (key, value) in [("compact", compact), ("theme", settings.theme.as_str())] {
        tx.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )
        .map_err(|_| "could not save settings".to_string())?;
    }
    tx.commit()
        .map_err(|_| "could not save settings".to_string())
}

fn is_executable_target(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "exe"
            | "bat"
            | "cmd"
            | "com"
            | "scr"
            | "msi"
            | "ps1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "jar"
            | "reg"
            | "lnk"
            | "cpl"
            | "msc"
            | "pif"
            | "hta"
    )
}

#[derive(Clone, Copy)]
enum LaunchAction {
    Open,
    Reveal,
}

fn launch_target(target: &Path, action: LaunchAction) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let native_path = target.to_string_lossy().replace('/', "\\");
        let mut command = Command::new("explorer.exe");
        match action {
            LaunchAction::Open => {
                command.arg(&native_path);
            }
            LaunchAction::Reveal => {
                command.raw_arg(format!("/select,\"{native_path}\""));
            }
        }
        command.spawn().map_err(|_| match action {
            LaunchAction::Open => "could not open file".to_string(),
            LaunchAction::Reveal => "could not reveal file".to_string(),
        })?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (target, action);
        Err("opening files is only supported on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use navigate_core::store::open;
    use tempfile::TempDir;

    #[test]
    fn organizer_root_prefix_handles_root_slash_and_empty() {
        assert_eq!(organizer_root_prefix("/").expect("root /"), "/");
        assert_eq!(
            organizer_root_prefix("/data/root").expect("root"),
            "/data/root/"
        );
        assert!(organizer_root_prefix("").is_err());
    }

    #[test]
    fn organizer_remove_missing_rejects_empty_root() {
        let dir = TempDir::new().expect("temp dir");
        let store = open(&dir.path().join("index.db")).expect("open store");
        let entries: Vec<FileEntry> = Vec::new();
        let err = remove_missing(&store, "", &entries).expect_err("empty root");
        assert_eq!(err, "invalid root key");
    }
}
