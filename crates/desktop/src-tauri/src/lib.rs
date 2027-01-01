//! Tauri shell for the navigate desktop app.

use serde::Serialize;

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

/// Start the Tauri shell.
pub fn configure() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![echo])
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
