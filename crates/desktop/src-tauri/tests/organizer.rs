//! Tests for the real organizer state and command logic.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use navigate_desktop::organizer::{
    OrganizerState, ProgressInfo, Settings, SettingsPatch, PHASE_IDLE,
};

struct TempRoot {
    path: PathBuf,
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

impl TempRoot {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "navigate-organizer-test-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn state_for(temp: &TempRoot) -> OrganizerState {
    OrganizerState::open(&temp.path().join("app-data").join("index.db")).expect("open state")
}

fn write_file(root: &Path, relative: &str, content: &str) -> PathBuf {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(&path, content).expect("write file");
    path
}

#[test]
fn index_folder_indexes_files_and_search_finds_them() {
    let temp = TempRoot::new();
    let root = temp.path().join("library");
    fs::create_dir_all(&root).expect("create library");
    write_file(&root, "alpha.txt", "first");
    write_file(&root, "notes.md", "second");
    write_file(&root, "nested/report.txt", "third");
    let state = state_for(&temp);

    let summary = state
        .index_folder(&root.to_string_lossy())
        .expect("index folder");
    assert_eq!(summary.entries, 3);
    assert_eq!(summary.removals, 0);

    let progress = state.get_progress().expect("progress");
    assert_eq!(
        progress,
        ProgressInfo {
            indexed: 3,
            total: 3,
            phase: PHASE_IDLE.to_string(),
            error: None,
        }
    );

    let matches = state.search("report", "all").expect("search report");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].name, "report.txt");
    assert_eq!(matches[0].kind, "file");

    let all = state.list().expect("list");
    assert_eq!(all.len(), 3);

    let folders = state.search("report", "folder").expect("search folder");
    assert!(folders.is_empty());
}

#[test]
fn reindex_reports_removals_and_stale_rows_disappear() {
    let temp = TempRoot::new();
    let root = temp.path().join("library");
    fs::create_dir_all(&root).expect("create library");
    write_file(&root, "keep.txt", "keep");
    let removed = write_file(&root, "gone.txt", "gone");
    let state = state_for(&temp);

    state
        .index_folder(&root.to_string_lossy())
        .expect("first index");
    fs::remove_file(removed).expect("delete one file");
    let summary = state
        .index_folder(&root.to_string_lossy())
        .expect("second index");
    assert_eq!(summary.entries, 1);
    assert_eq!(summary.removals, 1);
    assert!(state.search("gone", "all").expect("search gone").is_empty());
    assert_eq!(state.search("keep", "all").expect("search keep").len(), 1);
}

#[test]
fn index_folder_validates_the_root() {
    let temp = TempRoot::new();
    let state = state_for(&temp);

    assert_eq!(
        state.index_folder("   ").unwrap_err(),
        "enter a valid folder path"
    );
    assert_eq!(
        state.index_folder("relative/folder").unwrap_err(),
        "folder path must be absolute"
    );
    let missing = temp.path().join("missing");
    assert_eq!(
        state.index_folder(&missing.to_string_lossy()).unwrap_err(),
        "folder does not exist"
    );
    let file = write_file(temp.path(), "plain.txt", "x");
    assert_eq!(
        state.index_folder(&file.to_string_lossy()).unwrap_err(),
        "folder path is not a folder"
    );
    let progress = state.get_progress().expect("progress");
    assert_eq!(progress.phase, PHASE_IDLE);
}

#[test]
fn search_validates_query_and_kind() {
    let temp = TempRoot::new();
    let state = state_for(&temp);

    assert_eq!(
        state.search("\"unterminated", "all").unwrap_err(),
        "invalid search query"
    );
    assert_eq!(
        state.search("file", "other").unwrap_err(),
        "invalid kind filter"
    );
    assert_eq!(
        state.search(&"a".repeat(600), "all").unwrap_err(),
        "search query is too long"
    );
}

#[test]
fn settings_persist_across_reopen_and_reject_invalid_theme() {
    let temp = TempRoot::new();
    let db_path = temp.path().join("app-data").join("index.db");
    {
        let state = OrganizerState::open(&db_path).expect("open state");
        assert_eq!(
            state.get_settings().expect("default settings"),
            Settings {
                compact: false,
                theme: "light".to_string(),
            }
        );
        let updated = state
            .update_settings(SettingsPatch {
                compact: Some(true),
                theme: Some("dark".to_string()),
            })
            .expect("update settings");
        assert_eq!(
            updated,
            Settings {
                compact: true,
                theme: "dark".to_string(),
            }
        );
        assert_eq!(
            state
                .update_settings(SettingsPatch {
                    compact: None,
                    theme: Some("blue".to_string()),
                })
                .unwrap_err(),
            "invalid theme"
        );
    }
    let reopened = OrganizerState::open(&db_path).expect("reopen state");
    assert_eq!(
        reopened.get_settings().expect("persisted settings"),
        Settings {
            compact: true,
            theme: "dark".to_string(),
        }
    );
}

#[test]
fn open_and_reveal_validate_paths_without_spawning() {
    let temp = TempRoot::new();
    let root = temp.path().join("library");
    fs::create_dir_all(&root).expect("create library");
    let file = write_file(&root, "doc.txt", "hello");
    let state = state_for(&temp);

    assert_eq!(state.open_file("").unwrap_err(), "invalid file path");
    assert_eq!(
        state.open_file("relative/doc.txt").unwrap_err(),
        "file path must be absolute"
    );
    assert_eq!(
        state.open_file(&file.to_string_lossy()).unwrap_err(),
        "file is not indexed"
    );

    state
        .index_folder(&root.to_string_lossy())
        .expect("index folder");
    let indexed = state.search("doc", "all").expect("search");
    let indexed_path = indexed[0].path.clone();
    fs::remove_file(&file).expect("delete file");
    assert_eq!(
        state.open_file(&indexed_path).unwrap_err(),
        "file is no longer available"
    );
    assert_eq!(
        state.reveal_file(&indexed_path).unwrap_err(),
        "file is no longer available"
    );
}

#[test]
fn open_refuses_executable_files() {
    let temp = TempRoot::new();
    let root = temp.path().join("library");
    fs::create_dir_all(&root).expect("create library");
    let launcher = write_file(&root, "tool.EXE", "not a real executable");
    let state = state_for(&temp);
    state
        .index_folder(&root.to_string_lossy())
        .expect("index folder");
    let indexed_path = state.search("tool", "all").expect("search")[0].path.clone();
    assert_eq!(
        state.open_file(&indexed_path).unwrap_err(),
        "opening executable files is not allowed"
    );
    assert!(launcher.exists());
}
