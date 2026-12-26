//! What belongs to a message: its project, the linked ones, branches, items of the library and a document. It is found by
//! rules while the user writes, so it asks no model, costs nothing and starts only git.

use std::path::Path;

use lodestone_domain::detect::{detect, project_of, KnownItem, KnownLink, KnownProject, Related};
use lodestone_domain::library::in_project;
use lodestone_domain::links::in_words;
use lodestone_domain::text::one_line;
use lodestone_domain::understand::{AskedProject, Given};
use lodestone_domain::{Confidence, ItemBody, LibraryKind, Project};
use lodestone_git::{Git, GitError};
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

/// Most characters that are looked at. A long paste names what it is about at its beginning.
const MAX_TEXT: usize = 20_000;

/// Finds what belongs to a message. `project_id` is the project that is open, when one is.
#[tauri::command]
pub async fn request_detect(
    state: State<'_, AppState>,
    workspace_id: String,
    project_id: Option<String>,
    text: String,
) -> AppResult<Related> {
    related(&state, &workspace_id, project_id.as_deref(), &text).await
}

/// [`request_detect`] without the window.
pub async fn related(
    state: &AppState,
    workspace_id: &str,
    open: Option<&str>,
    text: &str,
) -> AppResult<Related> {
    let text: String = text.chars().take(MAX_TEXT).collect();
    let projects = state.store.list_projects(workspace_id).await?;
    let known: Vec<KnownProject> = projects.iter().map(known).collect();
    let chosen = project_of(&text, &known, open);
    let id = chosen.as_ref().map(|c| c.id.clone());
    let project = projects.iter().find(|p| Some(&p.id) == id.as_ref());
    let (Some(chosen), Some(project)) = (chosen, project) else {
        return Ok(Related::default());
    };
    let links = links_of(state, project, &projects).await?;
    let git = branches(Path::new(&project.root_path)).await;
    // Without git a message can still be about files.
    let (branches, here) = git.unwrap_or_else(|e| {
        tracing::debug!(error = %e, "the branches of a project cannot be read");
        (Vec::new(), None)
    });
    let library = state.store.list_library(workspace_id).await?;
    let items = in_project(&library, &project.id).into_iter();
    let items = items.filter(|i| can_be_asked_for(i.body.kind()));
    let items = items.map(|item| KnownItem {
        id: item.id.clone(),
        name: item.name.clone(),
        kind: item.body.kind(),
    });
    let items: Vec<_> = items.collect();
    let git = (&branches[..], here.as_deref());
    Ok(detect(&text, chosen, &known, &links, git, &items))
}

/// Most items of the library that Claude Code is told about.
const MAX_ITEMS: usize = 60;
/// Most characters of what one of them is for.
const MAX_ABOUT: usize = 200;

/// What Claude Code may choose from for a request of a project besides its branches, as text and as names, and the projects
/// that are linked for sure. A project without
/// links and without items costs nothing here.
pub(super) async fn to_choose_from(
    state: &AppState,
    project: &Project,
    text: &str,
) -> AppResult<(String, Given, Vec<AskedProject>)> {
    let workspace = &project.workspace_id;
    let found = related(state, workspace, Some(&project.id), text).await?;
    let (mut told, mut given) = (String::new(), Given::default());
    let mut linked = Vec::new();
    if !found.others.is_empty() {
        told += "\nOther projects:";
    }
    for other in found.others {
        let how = match (other.is_linked, other.is_on) {
            (true, true) => "linked",
            (true, false) => "perhaps linked",
            (false, _) => "the request names it",
        };
        told += &format!("\n- {}: {how}. {}", other.name, other.why);
        if other.is_linked && other.is_on {
            linked.push(AskedProject {
                name: other.name.clone(),
                changes: false,
                why: other.why,
            });
        }
        given.projects.push(other.name);
    }
    let library = state.store.list_library(workspace).await?;
    let items = in_project(&library, &project.id).into_iter();
    let items = items.filter(|i| can_be_asked_for(i.body.kind()));
    for (at, item) in items.take(MAX_ITEMS).enumerate() {
        if at == 0 {
            told += "\nIn the library:";
        }
        let about = match &item.body {
            ItemBody::Agent { description, .. }
            | ItemBody::Skill { description, .. }
            | ItemBody::Command { description, .. } => one_line(description, MAX_ABOUT),
            _ => String::new(),
        };
        told += &format!("\n- {} ({}): {about}", item.name, item.body.kind());
        given.items.push(item.name.clone());
    }
    Ok((told, given, linked))
}

fn known(project: &Project) -> KnownProject {
    KnownProject {
        id: project.id.clone(),
        name: project.name.clone(),
    }
}

/// Whether a message can ask for an item of this kind. A rule counts always, and nobody asks for it.
fn can_be_asked_for(kind: LibraryKind) -> bool {
    use LibraryKind::{Agent, Command, McpServer, Skill};
    matches!(kind, Agent | Command | McpServer | Skill)
}

/// The links of a project in both directions, those that the user kept and those that were only found.
async fn links_of(
    state: &AppState,
    project: &Project,
    projects: &[Project],
) -> AppResult<Vec<KnownLink>> {
    let name = |id: &str| {
        let found = projects.iter().find(|p| p.id == id);
        found.map_or("?", |p| p.name.as_str())
    };
    let other = |from: &str, to: &str| match project.id.as_str() {
        id if id == from => Some(to.to_owned()),
        id if id == to => Some(from.to_owned()),
        _ => None,
    };
    let kept = state
        .store
        .list_project_links(&project.workspace_id)
        .await?;
    let kept = kept.into_iter().filter_map(|l| {
        let words = in_words(l.kind, name(&l.from_id), name(&l.to_id));
        Some(KnownLink {
            project_id: other(&l.from_id, &l.to_id)?,
            why: format!("{words}: {}.", l.title),
            is_kept: true,
            is_sure: true,
        })
    });
    let found = state.store.list_found_links(&project.workspace_id).await?;
    let found = found.into_iter().filter_map(|l| {
        Some(KnownLink {
            project_id: other(&l.from_id, &l.to_id)?,
            is_sure: l.confidence == Confidence::High,
            why: l.why,
            is_kept: false,
        })
    });
    Ok(kept.chain(found).collect())
}

/// Every branch of a project, and the one that is checked out.
async fn branches(root: &Path) -> Result<(Vec<String>, Option<String>), GitError> {
    let own = Git.branches(root).await?;
    let here = own.iter().find(|b| b.is_current).map(|b| b.name.clone());
    let mut names: Vec<String> = own.into_iter().map(|b| b.name).collect();
    if let Some((remote, _)) = Git.remote(root).await? {
        for name in Git.remote_branches(root, &remote).await? {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok((names, here))
}
