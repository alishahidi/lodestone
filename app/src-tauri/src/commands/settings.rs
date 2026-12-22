//! `settings_*` commands for app-level settings.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// App-settings key for the UI theme.
pub const THEME_KEY: &str = "theme";

/// UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Dark (default).
    Dark,
    /// Light.
    Light,
    /// Follow the OS.
    System,
}

/// App-level settings shown on the App settings screen.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct AppSettings {
    /// UI theme.
    pub theme: Theme,
    /// Where Lodestone keeps its database, logs and backups.
    pub data_dir: String,
    /// The `claude` path override, if set.
    pub claude_path: Option<String>,
}

/// Reads the app settings.
#[tauri::command]
pub async fn settings_get_app(state: State<'_, AppState>) -> AppResult<AppSettings> {
    let theme = state
        .store
        .get_setting::<Theme>(THEME_KEY)
        .await?
        .unwrap_or(Theme::Dark);
    Ok(AppSettings {
        theme,
        data_dir: state.data_dir().display().to_string(),
        claude_path: state
            .claude_override()
            .await
            .map(|p| p.display().to_string()),
    })
}

/// Saves the UI theme.
#[tauri::command]
pub async fn settings_set_theme(state: State<'_, AppState>, theme: Theme) -> AppResult<()> {
    state
        .store
        .set_setting(THEME_KEY, &theme)
        .await
        .map_err(AppError::from)
}
