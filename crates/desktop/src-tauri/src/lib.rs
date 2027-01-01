//! Tauri shell for the navigate desktop app.

pub mod organizer;

use serde::Serialize;
use std::path::Path;
use tauri::{Manager, State};

use navigate_core::logging::{self, ErrorKind};
use organizer::{IndexSummary, IndexedFile, OrganizerState, ProgressInfo, Settings, SettingsPatch};

/// Maximum length accepted by the echo command input.
pub const MAX_ECHO_INPUT: usize = 1024;

/// Uniform redacted command response.
#[derive(Debug, Serialize)]
pub struct SafeErrorResponse {
    pub ok: bool,
    pub result: Option<String>,
    pub error: Option<String>,
}

/// Validate echo input at the command boundary.
pub fn validate_echo_input(text: &str) -> Result<(), SafeErrorResponse> {
    if text.trim().is_empty() {
        return Err(SafeErrorResponse {
            ok: false,
            result: None,
            error: Some("input must not be empty".to_string()),
        });
    }
    if text.len() > MAX_ECHO_INPUT {
        return Err(SafeErrorResponse {
            ok: false,
            result: None,
            error: Some(format!("input exceeds {}", MAX_ECHO_INPUT)),
        });
    }
    Ok(())
}

/// Echo command: validates input, offloads the work to spawn_blocking,
/// and returns the uppercase text.
#[tauri::command]
async fn echo(text: String) -> SafeErrorResponse {
    if let Err(response) = validate_echo_input(&text) {
        return response;
    }
    let join = tauri::async_runtime::spawn_blocking(move || text.to_uppercase());
    match join.await {
        Ok(value) => SafeErrorResponse {
            ok: true,
            result: Some(value),
            error: None,
        },
        Err(_) => SafeErrorResponse {
            ok: false,
            result: None,
            error: Some("worker failed".to_string()),
        },
    }
}

async fn run_blocking<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|_| "worker failed".to_string())?
}

/// Log an IPC failure with a typed kind and no input text.
fn log_ipc(phase: &'static str, root: Option<&str>, err: &str) {
    logging::emit(&logging::failure(
        "ipc",
        phase,
        ErrorKind::from_text(err),
        root.map(Path::new),
        None,
        None,
        0,
    ));
}

/// Run an IPC job and log a failure with a typed kind and no input text.
async fn run_ipc<T, F>(phase: &'static str, root: Option<&str>, job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let result = run_blocking(job).await;
    if let Err(err) = &result {
        log_ipc(phase, root, err);
    }
    result
}

/// Index a real folder into the local index.
#[tauri::command(rename = "indexFolder")]
async fn index_folder(
    state: State<'_, OrganizerState>,
    root: String,
) -> Result<IndexSummary, String> {
    let state = state.inner().clone();
    let logged_root = root.clone();
    run_ipc("index_folder", Some(&logged_root), move || {
        state.index_folder(&root)
    })
    .await
}

/// Search indexed files.
#[tauri::command]
async fn search(
    state: State<'_, OrganizerState>,
    query: String,
    kind: String,
) -> Result<Vec<IndexedFile>, String> {
    let state = state.inner().clone();
    run_ipc("search", None, move || state.search(&query, &kind)).await
}

/// List all indexed files.
#[tauri::command]
async fn list(state: State<'_, OrganizerState>) -> Result<Vec<IndexedFile>, String> {
    let state = state.inner().clone();
    run_ipc("list", None, move || state.list()).await
}

/// Read persisted settings.
#[tauri::command(rename = "getSettings")]
async fn get_settings(state: State<'_, OrganizerState>) -> Result<Settings, String> {
    let state = state.inner().clone();
    run_ipc("get_settings", None, move || state.get_settings()).await
}

/// Persist a partial settings update.
#[tauri::command(rename = "updateSettings")]
async fn update_settings(
    state: State<'_, OrganizerState>,
    settings: SettingsPatch,
) -> Result<Settings, String> {
    let state = state.inner().clone();
    run_ipc("update_settings", None, move || {
        state.update_settings(settings)
    })
    .await
}

/// Read the current index progress.
#[tauri::command(rename = "getProgress")]
async fn get_progress(state: State<'_, OrganizerState>) -> Result<ProgressInfo, String> {
    let state = state.inner().clone();
    run_ipc("get_progress", None, move || state.get_progress()).await
}

/// Open an indexed file with the operating system default action.
#[tauri::command(rename = "openFile")]
async fn open_file(state: State<'_, OrganizerState>, path: String) -> Result<(), String> {
    let state = state.inner().clone();
    run_ipc("open_file", None, move || state.open_file(&path)).await
}

/// Reveal an indexed file in the operating system file manager.
#[tauri::command(rename = "revealFile")]
async fn reveal_file(state: State<'_, OrganizerState>, path: String) -> Result<(), String> {
    let state = state.inner().clone();
    run_ipc("reveal_file", None, move || state.reveal_file(&path)).await
}

/// Start the Tauri shell.
pub fn configure() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|_| std::io::Error::other("could not resolve app data folder"))?;
            let state =
                OrganizerState::open(&data_dir.join("index.db")).map_err(std::io::Error::other)?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            echo,
            index_folder,
            search,
            list,
            get_settings,
            update_settings,
            get_progress,
            open_file,
            reveal_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn echo_command_uppercases_input() {
        let response = echo("hello".to_string()).await;
        assert!(response.ok);
        assert_eq!(response.result.as_deref(), Some("HELLO"));
    }

    #[tokio::test]
    async fn echo_command_rejects_empty_input() {
        let response = echo(String::new()).await;
        assert!(!response.ok);
        assert!(response.error.is_some());
    }
}

#[cfg(test)]
mod logging_tests {
    use super::*;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("sink lock").extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn log_ipc_does_not_store_error_text() {
        static LOCK: Mutex<()> = Mutex::new(());
        let _guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let sink = Arc::new(Mutex::new(Vec::new()));
        navigate_core::logging::set_capture_sink(Box::new(Sink(sink.clone())));

        log_ipc("search", None, "UNIQUE-IPC-MARKER search failed");

        navigate_core::logging::clear_capture_sink();
        let bytes = sink.lock().expect("sink bytes").clone();
        let logs = String::from_utf8(bytes).expect("utf8 logs");
        assert!(!logs.contains("UNIQUE-IPC-MARKER"), "leaked: {logs}");
        assert!(logs.contains(r#""op":"ipc""#), "logs: {logs}");
        assert!(logs.contains(r#""phase":"search""#), "logs: {logs}");
        assert!(logs.contains(r#""error":"other""#), "logs: {logs}");
    }
}
