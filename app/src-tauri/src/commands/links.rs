//! `link_*` commands: how the projects of a workspace depend on each other.

use lodestone_domain::{FoundLink, LinkDraft, ProjectLink};
use lodestone_library::holds_secret;
use lodestone_links::{find, Place};
use serde::Serialize;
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

/// What a look through the projects found.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct Detected {
    /// Every link that waits for the user, also from before.
    pub found: Vec<FoundLink>,
    /// What was left out, in words for the user.
    pub notes: Vec<String>,
}

/// The links that were found and that wait for the user.
#[tauri::command]
pub async fn link_found(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<FoundLink>> {
    state.store.get_workspace(&workspace_id).await?;
    Ok(state.store.list_found_links(&workspace_id).await?)
}

/// Looks through the files of every project of a workspace for links. It only reads, and starts no program.
#[tauri::command]
pub async fn link_detect(state: State<'_, AppState>, workspace_id: String) -> AppResult<Detected> {
    state.store.get_workspace(&workspace_id).await?;
    let projects = state.store.list_projects(&workspace_id).await?;
    let places: Vec<Place> = projects
        .into_iter()
        .map(|p| Place {
            id: p.id,
            name: p.name,
            root: p.root_path.into(),
        })
        .collect();
    let seen = tauri::async_runtime::spawn_blocking(move || find(&places));
    let mut seen = seen.await.map_err(|e| {
        AppError::new("internal", "The projects could not be read.").with_details(e.to_string())
    })?;
    // What it is called becomes a link with one click, and that is told to sessions.
    seen.links
        .retain(|l| !holds_secret(&l.title) && !holds_secret(&l.why));
    let store = &state.store;
    store
        .save_found_links(&workspace_id, &seen.links, &seen.unread)
        .await?;
    Ok(Detected {
        found: store.list_found_links(&workspace_id).await?,
        notes: seen.notes,
    })
}

/// Makes a link of one that was found.
#[tauri::command]
pub async fn link_keep(state: State<'_, AppState>, id: String) -> AppResult<ProjectLink> {
    Ok(state.store.keep_found_link(&id).await?)
}

/// Dismisses a link that was found. It is not suggested again.
#[tauri::command]
pub async fn link_dismiss(state: State<'_, AppState>, id: String) -> AppResult<()> {
    Ok(state.store.dismiss_found_link(&id).await?)
}
