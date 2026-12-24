//! Looking whether tasks can work in a project.

use lodestone_git::Git;
use lodestone_orchestrator::commands::COMMAND_LIMIT;
use lodestone_orchestrator::look::ProjectLook;
use serde::Serialize;
use tauri::State;

use crate::commands::task::STOP_LIMIT;
use crate::error::AppResult;
use crate::state::AppState;

/// The last look at a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct LastLook {
    /// What it found. `None` when nobody looked yet.
    pub look: Option<ProjectLook>,
    /// It is looked at now.
    pub is_looking: bool,
}

/// Tries the project's commands in a folder of its own and says what tasks would miss. It ends when that is done.
#[tauri::command]
pub async fn project_look(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<ProjectLook> {
    let work = state.work.clone();
    Ok(work
        .look_at(&Git, state.data_dir(), &project_id, COMMAND_LIMIT)
        .await?)
}

/// What the last look at a project found, and whether one goes on.
#[tauri::command]
pub async fn project_last_look(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<LastLook> {
    Ok(LastLook {
        look: state.work.last_look(&project_id).await?,
        is_looking: state.work.looks_at(&project_id).await,
    })
}

/// Ends the look that goes on.
#[tauri::command]
pub async fn project_stop_look(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    state.work.stop_look(&project_id, STOP_LIMIT).await;
    Ok(())
}
