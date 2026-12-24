//! `settings_*` commands for app-level settings.

use lodestone_orchestrator::limits::goes_on_after_limit;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::by_hand::open_commands;
use crate::error::{AppError, AppResult};
use crate::open_with::OpenCommands;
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
    /// Work that met the limit of the Claude plan goes on by itself after it.
    pub go_on_after_limit: bool,
    /// The commands for the editor, the terminal and the file manager.
    pub open_with: OpenCommands,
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
        open_with: open_commands(&state).await?,
        go_on_after_limit: goes_on_after_limit(&state.store).await?,
    })
}

/// Lets work go on by itself after a limit of the Claude plan, or not.
#[tauri::command]
pub async fn settings_set_go_on_after_limit(state: State<'_, AppState>, on: bool) -> AppResult<()> {
    Ok(state.work.go_on_after_limit(on).await?)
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
