//! `notification_*` commands: whether Lodestone may tell the user something on their desktop.

use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::notifications::{self, Note, SharedDesktop};
use crate::state::AppState;

/// How it is with notifications on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub struct NotificationSettings {
    /// Whether the user wants them.
    pub on: bool,
    /// Whether anything on this desktop shows them.
    pub possible: bool,
}

/// Reads whether the user wants notifications, and asks the desktop whether it can show them.
#[tauri::command]
pub async fn notification_settings(
    state: State<'_, AppState>,
    desktop: State<'_, SharedDesktop>,
) -> AppResult<NotificationSettings> {
    let desktop = desktop.inner().clone();
    let asked = tauri::async_runtime::spawn_blocking(move || desktop.0.is_there());
    Ok(NotificationSettings {
        on: notifications::is_on(&state.store).await?,
        possible: asked.await.unwrap_or(false),
    })
}

/// Saves whether the user wants notifications.
#[tauri::command]
pub async fn notification_set(state: State<'_, AppState>, on: bool) -> AppResult<()> {
    Ok(notifications::set_on(&state.store, on).await?)
}

/// Shows one now, so that the user sees how they look.
#[tauri::command]
pub async fn notification_try(desktop: State<'_, SharedDesktop>) -> AppResult<()> {
    let shown = notifications::show(&desktop, Note::trial()).await;
    shown.map_err(|why| {
        AppError::new("desktop", "Your desktop did not show the notification.").with_details(why)
    })
}
