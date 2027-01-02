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
use navigate_core::scan::{scan_root, ScanOptions};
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
}

/// Shared application state for the organizer commands.
#[derive(Clone)]
pub struct OrganizerState {
    inner: Arc<Mutex<Organizer>>,
    progress: Arc<Mutex<ProgressInfo>>,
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
            inner: Arc::new(Mutex::new(Organizer { store, settings })),
            progress: Arc::new(Mutex::new(ProgressInfo {
                indexed: 0,
                total: 0,
                phase: PHASE_IDLE.to_string(),
                error: None,
            })),
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Organizer>, String> {
        self.inner
            .lock()
            .map_err(|_| "organizer state is unavailable".to_string())
    }

    fn progress_lock(&self) -> Result<MutexGuard<'_, ProgressInfo>, String> {
        self.progress
            .lock()
            .map_err(|_| "organizer state is unavailable".to_string())
    }

    /// Return the current progress snapshot.
    pub fn get_progress(&self) -> Result<ProgressInfo, String> {
        Ok(self.progress_lock()?.clone())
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

        let organizer = self
            .lock()
            .map_err(|_| "organizer state is unavailable".to_string())?;
        let tx = organizer
            .store
            .transaction()
            .map_err(|_| "indexing failed".to_string())?;

        let mut failure: Option<String> = None;
        let mut removals = 0;
        for chunk in entries.chunks(INDEX_BATCH_SIZE) {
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
                if Store::upsert_file_in_tx(&tx, &record).is_err() {
                    failure = Some("indexing failed".to_string());
                    break;
                }
            }
            if failure.is_some() {
                break;
            }
            if let Ok(mut progress) = self.progress_lock() {
                progress.indexed = progress.indexed.saturating_add(chunk.len());
            }
        }

        if failure.is_none() {
            let known: HashSet<String> = entries
                .iter()
                .map(|entry| entry.path.to_string_lossy().into_owned())
                .collect();
            match Store::prune_root_in_tx(&tx, &root_key, &known) {
                Ok(count) => removals = count,
                Err(_) => failure = Some("indexing failed".to_string()),
            }
        }

        if let Some(err) = &failure {
            if let Ok(mut progress) = self.progress_lock() {
                progress.phase = PHASE_IDLE.to_string();
                progress.error = Some(err.clone());
            }
            drop(tx);
            drop(organizer);
            return Err(err.clone());
        }

        if tx.commit().is_err() {
            if let Ok(mut progress) = self.progress_lock() {
                progress.phase = PHASE_IDLE.to_string();
                progress.error = Some("indexing failed".to_string());
            }
            drop(organizer);
            return Err("indexing failed".to_string());
        }

        if let Ok(mut progress) = self.progress_lock() {
            *progress = ProgressInfo {
                indexed: total,
                total,
                phase: PHASE_IDLE.to_string(),
                error: None,
            };
        }
        drop(organizer);
        Ok(IndexSummary {
            entries: total,
            removals,
        })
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
        let mut progress = self.progress_lock()?;
        if progress.phase != PHASE_IDLE {
            return Err("index is already running".to_string());
        }
        *progress = ProgressInfo {
            indexed: 0,
            total: 0,
            phase: PHASE_SCANNING.to_string(),
            error: None,
        };
        Ok(())
    }

    fn begin_indexing(&self, total: usize) -> Result<(), String> {
        let mut progress = self.progress_lock()?;
        *progress = ProgressInfo {
            indexed: 0,
            total,
            phase: PHASE_INDEXING.to_string(),
            error: None,
        };
        Ok(())
    }

    fn finish_with_error(&self, message: &str) {
        if let Ok(mut progress) = self.progress_lock() {
            progress.phase = PHASE_IDLE.to_string();
            progress.error = Some(message.to_string());
        }
    }

    fn indexed_existing_path(&self, path: &str) -> Result<PathBuf, String> {
        validate_path_input(path)?;
        let organizer = self.lock()?;
        let indexed = organizer
            .store
            .is_indexed(path)
            .map_err(|_| "could not check the index".to_string())?;
        if !indexed {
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

fn load_settings(store: &Store) -> Result<Settings, String> {
    let mut settings = Settings {
        compact: false,
        theme: "light".to_string(),
    };
    let rows = store
        .load_settings()
        .map_err(|_| "could not load settings".to_string())?;
    for (key, value) in rows {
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
    store
        .save_settings(settings.compact, &settings.theme)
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
    fn index_folder_rolls_back_all_writes_when_a_row_fails() {
        let dir = TempDir::new().expect("temp dir");
        let root = dir.path().join("root");
        fs::create_dir_all(&root).expect("mkdir root");
        fs::write(root.join("aaa-good.txt"), "good").expect("write good");
        fs::write(root.join("zzz-bad.txt"), "bad").expect("write bad");

        let db = dir.path().join("index.db");
        let store = open(&db).expect("open store");
        store
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_bad BEFORE INSERT ON files
                 WHEN NEW.path LIKE '%zzz-bad.txt'
                 BEGIN SELECT RAISE(ABORT, 'boom'); END;",
            )
            .expect("create trigger");

        let organizer = OrganizerState::open(&db).expect("open organizer");
        assert!(organizer
            .index_folder(root.to_str().expect("root path"))
            .is_err());

        let listings = organizer.list().expect("list");
        assert!(
            listings
                .iter()
                .all(|file| !file.path.ends_with("aaa-good.txt")),
            "good row survived rollback: {listings:?}"
        );
        let progress = organizer.get_progress().expect("progress");
        assert_eq!(progress.phase, PHASE_IDLE);
        assert_eq!(progress.error.as_deref(), Some("indexing failed"));
    }

    #[test]
    fn indexed_existing_path_accepts_indexed_and_rejects_unindexed() {
        let dir = TempDir::new().expect("temp dir");
        let root = dir.path().join("root");
        fs::create_dir_all(&root).expect("mkdir root");
        let indexed_path = root.join("a.txt");
        fs::write(&indexed_path, "a").expect("write");

        let organizer = OrganizerState::open(&dir.path().join("index.db")).expect("open organizer");
        organizer
            .index_folder(root.to_str().expect("root"))
            .expect("index");

        let stored = organizer
            .list()
            .expect("list")
            .into_iter()
            .find(|file| file.path.ends_with("a.txt"))
            .expect("indexed row")
            .path;
        assert!(organizer.indexed_existing_path(&stored).is_ok());

        let unindexed = root.join("unindexed.txt");
        fs::write(&unindexed, "u").expect("write unindexed");
        assert_eq!(
            organizer
                .indexed_existing_path(&unindexed.to_string_lossy())
                .expect_err("existing unindexed file must be rejected"),
            "file is not indexed"
        );

        fs::remove_file(&stored).expect("remove indexed file");
        assert_eq!(
            organizer
                .indexed_existing_path(&stored)
                .expect_err("deleted indexed file must be rejected"),
            "file is no longer available"
        );
    }

    #[test]
    fn settings_round_trip_through_curated_reads() {
        let dir = TempDir::new().expect("temp dir");
        let db = dir.path().join("index.db");
        let organizer = OrganizerState::open(&db).expect("open organizer");
        assert_eq!(organizer.get_settings().expect("settings").theme, "light");

        let updated = organizer
            .update_settings(SettingsPatch {
                compact: Some(true),
                theme: Some("dark".to_string()),
            })
            .expect("update");
        assert!(updated.compact);
        assert_eq!(updated.theme, "dark");

        let reopened = OrganizerState::open(&db).expect("reopen");
        assert_eq!(reopened.get_settings().expect("settings"), updated);

        let theme_only = reopened
            .update_settings(SettingsPatch {
                compact: None,
                theme: Some("light".to_string()),
            })
            .expect("theme-only update");
        assert!(theme_only.compact);
        assert_eq!(theme_only.theme, "light");

        let reopened_again = OrganizerState::open(&db).expect("reopen again");
        assert!(reopened_again.get_settings().expect("settings").compact);
        assert_eq!(
            reopened_again.get_settings().expect("settings").theme,
            "light"
        );
    }
}
