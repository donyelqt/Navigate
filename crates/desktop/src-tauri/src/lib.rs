//! Tauri shell for the navigate desktop app.

pub mod organizer;

use serde::Serialize;
use tauri::{Manager, State};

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

/// Index a real folder into the local index.
#[tauri::command(rename = "indexFolder")]
async fn index_folder(
    state: State<'_, OrganizerState>,
    root: String,
) -> Result<IndexSummary, String> {
    let state = state.inner().clone();
    run_blocking(move || state.index_folder(&root)).await
}

/// Search indexed files.
#[tauri::command]
async fn search(
    state: State<'_, OrganizerState>,
    query: String,
    kind: String,
) -> Result<Vec<IndexedFile>, String> {
    let state = state.inner().clone();
    run_blocking(move || state.search(&query, &kind)).await
}

/// List all indexed files.
#[tauri::command]
async fn list(state: State<'_, OrganizerState>) -> Result<Vec<IndexedFile>, String> {
    let state = state.inner().clone();
    run_blocking(move || state.list()).await
}

/// Read persisted settings.
#[tauri::command(rename = "getSettings")]
async fn get_settings(state: State<'_, OrganizerState>) -> Result<Settings, String> {
    let state = state.inner().clone();
    run_blocking(move || state.get_settings()).await
}

/// Persist a partial settings update.
#[tauri::command(rename = "updateSettings")]
async fn update_settings(
    state: State<'_, OrganizerState>,
    settings: SettingsPatch,
) -> Result<Settings, String> {
    let state = state.inner().clone();
    run_blocking(move || state.update_settings(settings)).await
}

/// Read the current index progress.
#[tauri::command(rename = "getProgress")]
async fn get_progress(state: State<'_, OrganizerState>) -> Result<ProgressInfo, String> {
    let state = state.inner().clone();
    run_blocking(move || state.get_progress()).await
}

/// Open an indexed file with the operating system default action.
#[tauri::command(rename = "openFile")]
async fn open_file(state: State<'_, OrganizerState>, path: String) -> Result<(), String> {
    let state = state.inner().clone();
    run_blocking(move || state.open_file(&path)).await
}

/// Reveal an indexed file in the operating system file manager.
#[tauri::command(rename = "revealFile")]
async fn reveal_file(state: State<'_, OrganizerState>, path: String) -> Result<(), String> {
    let state = state.inner().clone();
    run_blocking(move || state.reveal_file(&path)).await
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
