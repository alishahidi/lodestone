//! `link_*` commands: how the projects of a workspace depend on each other.

use lodestone_domain::{LinkDraft, ProjectLink};
use lodestone_library::holds_secret;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Every link of a workspace, oldest first.
#[tauri::command]
pub async fn link_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<ProjectLink>> {
    state.store.get_workspace(&workspace_id).await?;
    Ok(state.store.list_project_links(&workspace_id).await?)
}

/// A contract note becomes part of what the sessions of both projects read, so a secret must not get in.
fn refuse_secrets(draft: &LinkDraft) -> AppResult<()> {
    if holds_secret(&draft.title) || holds_secret(&draft.note) {
        return Err(AppError::new(
            "secret",
            "This looks like it holds a secret, such as a key. Write ${NAME} instead, and keep the value in \
             your environment.",
        ));
    }
    Ok(())
}

/// Adds a link between two projects.
#[tauri::command]
pub async fn link_create(state: State<'_, AppState>, draft: LinkDraft) -> AppResult<ProjectLink> {
    refuse_secrets(&draft)?;
    Ok(state.store.create_link(draft).await?)
}

/// Changes a link, with its contract note and the tasks that touch it.
#[tauri::command]
pub async fn link_update(
    state: State<'_, AppState>,
    id: String,
    draft: LinkDraft,
) -> AppResult<ProjectLink> {
    refuse_secrets(&draft)?;
    Ok(state.store.update_link(&id, draft).await?)
}

/// Deletes a link. The projects and their tasks stay as they are.
#[tauri::command]
pub async fn link_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    Ok(state.store.delete_link(&id).await?)
}
