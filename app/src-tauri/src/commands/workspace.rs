//! `workspace_*` commands.

use lodestone_domain::Workspace;
use tauri::State;

use crate::commands::by_hand::refuse_while_with_you;
use crate::commands::changes::end_change_plans;
use crate::commands::inbox::end_reading;
use crate::commands::plan::end_planning;
use crate::commands::task::{end_checks, end_work};
use crate::error::AppResult;
use crate::state::AppState;

/// All workspaces, by name.
#[tauri::command]
pub async fn workspace_list(state: State<'_, AppState>) -> AppResult<Vec<Workspace>> {
    Ok(state.store.list_workspaces().await?)
}

/// One workspace.
#[tauri::command]
pub async fn workspace_get(state: State<'_, AppState>, id: String) -> AppResult<Workspace> {
    Ok(state.store.get_workspace(&id).await?)
}

/// Creates a workspace.
#[tauri::command]
pub async fn workspace_create(
    state: State<'_, AppState>,
    name: String,
    description: String,
) -> AppResult<Workspace> {
    Ok(state.store.create_workspace(&name, &description).await?)
}

/// Renames a workspace and updates its description.
#[tauri::command]
pub async fn workspace_update(
    state: State<'_, AppState>,
    id: String,
    name: String,
    description: String,
) -> AppResult<Workspace> {
    Ok(state
        .store
        .update_workspace(&id, &name, &description)
        .await?)
}

/// Deletes a workspace's records and stops its planning and its Inbox (project folders on disk are untouched).
#[tauri::command]
pub async fn workspace_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let projects = state.store.list_projects(&id).await?;
    // Before anything is removed anywhere.
    for project in &projects {
        refuse_while_with_you(&state, &project.id).await?;
    }
    for project in &projects {
        end_work(&state, &project.id).await?;
        end_planning(&state, &project.id).await?;
        end_checks(&state, &project.id).await?;
    }
    for dropped in state.store.list_drops(&id).await? {
        end_reading(&state, &dropped.id).await?;
    }
    end_change_plans(&state, &id, None).await?;
    state.store.delete_workspace(&id).await?;
    Ok(())
}
