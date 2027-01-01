//! `link_*` commands: how the projects of a workspace depend on each other.

use std::path::{Path, PathBuf};

use lodestone_domain::{FoundLink, LinkCall, LinkCalls, LinkDraft, Project, ProjectLink};
use lodestone_git::{Git, GitError};
use lodestone_library::holds_secret;
use lodestone_links::{is_build_file, look, Between, BranchFile, Found, Place};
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

/// The build files on the branches that the people of a project share. A folder without a repository has none.
async fn on_branches(root: &Path) -> Result<Vec<BranchFile>, GitError> {
    if !root.join(".git").exists() {
        return Ok(vec![]);
    }
    let files = Git.files_of_shared_branches(root, is_build_file).await?;
    let files = files.into_iter().map(|file| BranchFile {
        branch: file.branch,
        path: file.path,
        text: file.text,
    });
    Ok(files.collect())
}

/// Looks through the files of every project of a workspace for links, also through the build files on its shared
/// branches. It only reads. The only program that it starts is git.
#[tauri::command]
pub async fn link_detect(state: State<'_, AppState>, workspace_id: String) -> AppResult<Detected> {
    look_for_links(&state, &workspace_id).await
}

/// What stands behind each link of a workspace, as the last look saw it. A link that nobody looked at yet is not here.
#[tauri::command]
pub async fn link_calls(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<LinkCalls>> {
    state.store.get_workspace(&workspace_id).await?;
    Ok(state.store.list_link_calls(&workspace_id).await?)
}

/// Looks again at what stands behind the links of one project, as the files are now. It only reads. Gives those links.
#[tauri::command]
pub async fn link_look(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<LinkCalls>> {
    let store = &state.store;
    let project = store.get_project(&project_id).await?;
    let mut links = store.list_project_links(&project.workspace_id).await?;
    links.retain(|l| l.from_id == project_id || l.to_id == project_id);
    if links.is_empty() {
        return Ok(vec![]);
    }
    let mut projects = store.list_projects(&project.workspace_id).await?;
    projects.retain(|p| links.iter().any(|l| l.from_id == p.id || l.to_id == p.id));
    let places = projects.into_iter().map(|p| place(p, vec![])).collect();
    read(&state, &project.workspace_id, places, &links).await?;
    let mut calls = store.list_link_calls(&project.workspace_id).await?;
    calls.retain(|c| links.iter().any(|l| l.id == c.link_id));
    Ok(calls)
}

fn place(project: Project, branches: Vec<BranchFile>) -> Place {
    Place {
        id: project.id,
        name: project.name,
        root: PathBuf::from(project.root_path),
        branches,
    }
}

/// Reads the projects, and keeps what stands behind these links.
async fn read(
    state: &AppState,
    workspace_id: &str,
    places: Vec<Place>,
    links: &[ProjectLink],
) -> AppResult<Found> {
    let known = state.store.list_link_calls(workspace_id).await?;
    let known_of = |id: &str| known.iter().find(|c| c.link_id == id);
    let between = links.iter().map(|l| Between {
        link_id: l.id.clone(),
        from_id: l.from_id.clone(),
        to_id: l.to_id.clone(),
        kind: l.kind,
        known: known_of(&l.id).map_or_else(Vec::new, |c| c.calls.clone()),
    });
    let between: Vec<Between> = between.collect();
    let seen = tauri::async_runtime::spawn_blocking(move || look(&places, &between));
    let mut seen = seen.await.map_err(|e| {
        AppError::new("internal", "The projects could not be read.").with_details(e.to_string())
    })?;
    let is_open = |c: &LinkCall| {
        let there = c.there.as_deref().unwrap_or_default();
        ![c.name.as_str(), &c.place, &c.words, there]
            .into_iter()
            .any(holds_secret)
    };
    for (_, calls) in &mut seen.calls {
        calls.retain(is_open);
    }
    let looked: Vec<(&ProjectLink, &[LinkCall])> = seen
        .calls
        .iter()
        .filter_map(|(id, calls)| {
            let link = links.iter().find(|l| l.id == *id)?;
            Some((link, calls.as_slice()))
        })
        .collect();
    state.store.save_link_calls(&looked).await?;
    Ok(seen)
}

/// [`link_detect`] without the window.
pub async fn look_for_links(state: &AppState, workspace_id: &str) -> AppResult<Detected> {
    state.store.get_workspace(workspace_id).await?;
    let projects = state.store.list_projects(workspace_id).await?;
    let links = state.store.list_project_links(workspace_id).await?;
    let mut places = vec![];
    let mut notes = vec![];
    for project in projects {
        let branches = on_branches(Path::new(&project.root_path))
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "the branches of a project could not be read");
                let name = &project.name;
                notes.push(format!(
                    "Only the files in the folder of {name} were read, and no other branch."
                ));
                vec![]
            });
        places.push(place(project, branches));
    }
    let mut seen = read(state, workspace_id, places, &links).await?;
    notes.append(&mut seen.notes);
    // What it is called becomes a link with one click, and that is told to sessions.
    seen.links
        .retain(|l| !holds_secret(&l.title) && !holds_secret(&l.why));
    let store = &state.store;
    store
        .save_found_links(workspace_id, &seen.links, &seen.unread)
        .await?;
    Ok(Detected {
        found: store.list_found_links(workspace_id).await?,
        notes,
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
