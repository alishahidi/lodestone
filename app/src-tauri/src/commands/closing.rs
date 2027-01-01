//! `close_*` commands: the window asks whether it may close while something runs, or while it holds words that would be lost.

use tauri::{AppHandle, State};

use crate::closing::{self, AtWork, CloseAnswer, Closing};
use crate::error::AppResult;
use crate::state::AppState;

/// The user can read the question that `close:asked` asked for. Without this, the desktop asks them.
#[tauri::command]
pub async fn close_shown(closing: State<'_, Closing>) -> AppResult<()> {
    closing.is_shown();
    Ok(())
}

/// Whether the window holds words that are never written to the disk. Only yes or no comes here, and not the words.
#[tauri::command]
pub async fn close_holds(closing: State<'_, Closing>, holds: bool) -> AppResult<()> {
    closing.holds_words(holds);
    Ok(())
}

/// What would be stopped now.
#[tauri::command]
pub async fn close_work(state: State<'_, AppState>) -> AppResult<AtWork> {
    Ok(closing::at_work(&state).await)
}

/// What the user answered. The window closes when everything has ended.
#[tauri::command]
pub async fn close_answer(
    app: AppHandle,
    state: State<'_, AppState>,
    closing: State<'_, Closing>,
    answer: CloseAnswer,
) -> AppResult<()> {
    closing::answer(&state, &closing, &app, answer).await;
    Ok(())
}
