//! `message_*` commands: what the tasks of one project tell a linked project.

use lodestone_domain::{ProjectMessage, TaskMessage};
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

/// Every message between the projects of a workspace, the newest first.
#[tauri::command]
pub async fn message_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<ProjectMessage>> {
    state.store.get_workspace(&workspace_id).await?;
    Ok(state.store.list_project_messages(&workspace_id).await?)
}

/// Dismisses a message: no other task is told it.
#[tauri::command]
pub async fn message_dismiss(state: State<'_, AppState>, id: String) -> AppResult<ProjectMessage> {
    Ok(state.store.dismiss_message(&id).await?)
}

/// Lets the next task that starts be told a message, also when it was dismissed or read before.
#[tauri::command]
pub async fn message_tell_again(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<ProjectMessage> {
    Ok(state.store.tell_message_again(&id).await?)
}

/// Tells a message to the session that works on a task now. It reads it after the step that runs.
#[tauri::command]
pub async fn message_send_now(
    state: State<'_, AppState>,
    id: String,
    task_id: String,
) -> AppResult<TaskMessage> {
    Ok(state.work.pass_on(&id, &task_id).await?)
}
