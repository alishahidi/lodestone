//! `updates_*` commands: whether there is a newer Lodestone.

use lodestone_store::now_ms;
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;
use crate::updates::{self, Updates};

/// What is known about a newer version. GitHub is asked first when the user allowed it and it is time, or when they want it now.
#[tauri::command]
pub async fn updates_look(state: State<'_, AppState>, now_please: bool) -> AppResult<Updates> {
    let version = env!("CARGO_PKG_VERSION");
    Ok(updates::look(
        &state.store,
        version,
        now_ms(),
        now_please,
        updates::ask_github,
    )
    .await?)
}

/// Lets Lodestone ask by itself once a day, or not.
#[tauri::command]
pub async fn updates_set_on(state: State<'_, AppState>, on: bool) -> AppResult<()> {
    Ok(updates::set_on(&state.store, on).await?)
}

/// Does not name this version by itself any more.
#[tauri::command]
pub async fn updates_skip(state: State<'_, AppState>, version: String) -> AppResult<()> {
    Ok(updates::skip(&state.store, &version).await?)
}
