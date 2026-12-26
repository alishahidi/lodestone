//! `text_edit`: what the menu of a text does in the real window.

use serde::Deserialize;
use tauri::WebviewWindow;

use crate::error::{AppError, AppResult};

/// What somebody does with the text that is chosen, or with the field that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum TextEdit {
    /// Takes it out and keeps it in the clipboard.
    Cut,
    /// Keeps it in the clipboard.
    Copy,
    /// Writes what is in the clipboard.
    Paste,
}

/// Does it as the menu of the webview would. A page may not read the clipboard by itself, so this asks the webview. Pasted
/// pictures and "undo" work as with the keyboard.
#[tauri::command]
pub async fn text_edit(window: WebviewWindow, edit: TextEdit) -> AppResult<()> {
    let failed = |e: tauri::Error| {
        AppError::new("internal", "The window could not do that.").with_details(e.to_string())
    };
    window
        .with_webview(move |webview| run(&webview, edit))
        .map_err(failed)
}

#[cfg(target_os = "linux")]
fn run(webview: &tauri::webview::PlatformWebview, edit: TextEdit) {
    use webkit2gtk::WebViewExt;
    webview.inner().execute_editing_command(match edit {
        TextEdit::Cut => "Cut",
        TextEdit::Copy => "Copy",
        TextEdit::Paste => "Paste",
    });
}

#[cfg(not(target_os = "linux"))]
fn run(_webview: &tauri::webview::PlatformWebview, edit: TextEdit) {
    tracing::warn!(?edit, "this system has no menu for texts yet");
}
