//! `inbox_*` commands: what somebody dropped, the proposals that Claude Code makes of it, and what the user
//! decides about them.

use std::path::PathBuf;

use lodestone_domain::inbox::DropReview;
use lodestone_domain::{
    InboxDrop, InboxKind, LibraryItem, Material, MaterialContent, Project, ProposalDraft,
    ProposalState, TaskDraft,
};
use lodestone_inbox::{edit_proposal, gather, Dropped, Inbox};
use lodestone_library::{LibraryError, ProjectLibrary};
use lodestone_runner::ClaudeRunner;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use super::library::{state_of, texts_of, LibraryFileTexts, ProjectLibraryState};
use super::plan::{follow, Progress};
use super::task::STOP_LIMIT;
use crate::active_runs::Job;
use crate::error::{AppError, AppResult};
use crate::events::InboxProgressEvent;
use crate::state::AppState;

/// The id of a reading in [`crate::active_runs::ActiveRuns`]: a drop is read once at a time.
fn reading_id(drop_id: &str) -> String {
    format!("inbox-{drop_id}")
}

/// Something in the Inbox, and whether Claude Code reads it now.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct InboxEntry {
    /// What was dropped.
    pub dropped: InboxDrop,
    /// Whether it is being read.
    pub reading: bool,
}

impl InboxEntry {
    fn new(state: &AppState, dropped: InboxDrop) -> Self {
        let reading = state.runs.is_active(&reading_id(&dropped.id));
        Self { dropped, reading }
    }
}

/// Everything in the Inbox of a workspace, newest first, also what is done.
#[tauri::command]
pub async fn inbox_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<InboxEntry>> {
    let all = state.store.list_drops(&workspace_id).await?;
    let entries = all.into_iter().map(|d| InboxEntry::new(&state, d));
    Ok(entries.collect())
}

/// What became of something that was dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InboxAdded {
    /// It is in the Inbox, and can be read.
    Material {
        /// Its id.
        drop_id: String,
    },
    /// It is a folder that already holds rules, skills and so on. It is not in the Inbox: the library imports it.
    Setup {
        /// The folder.
        address: String,
    },
}

/// Keeps a text and files for the Inbox, without the secrets that can be found. Nobody reads it yet.
#[tauri::command]
pub async fn inbox_add(
    state: State<'_, AppState>,
    workspace_id: String,
    text: String,
    paths: Vec<String>,
) -> AppResult<InboxAdded> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let dropped = gather(&text, &paths).await;
    let dropped = dropped.map_err(|e| AppError::new("invalid", e.to_string()))?;
    Ok(match dropped {
        Dropped::Setup(folder) => InboxAdded::Setup {
            address: folder.display().to_string(),
        },
        Dropped::Material(new) => InboxAdded::Material {
            drop_id: state.store.add_drop(&workspace_id, &new).await?.id,
        },
    })
}

/// Keeps what the user wants to change in the library, in their own words, as an entry of the Inbox. `item_id` is the
/// item that is open on the screen. Nobody reads it yet, and nothing changes before the user accepts a proposal.
#[tauri::command]
pub async fn inbox_wish(
    state: State<'_, AppState>,
    workspace_id: String,
    text: String,
    item_id: Option<String>,
) -> AppResult<InboxEntry> {
    let gathered = gather(&text, &[]).await;
    let Dropped::Material(mut new) =
        gathered.map_err(|e| AppError::new("invalid", e.to_string()))?
    else {
        return Err(AppError::new("invalid", "Say what should change first."));
    };
    new.kind = InboxKind::Wish;
    let items = state.store.list_library(&workspace_id).await?;
    let open = items.iter().find(|item| Some(&item.id) == item_id.as_ref());
    new.material.extend(open.map(|item| Material {
        name: "The item that is open on the screen".into(),
        content: MaterialContent::Text(format!("{} \"{}\"", item.body.kind().as_str(), item.name)),
    }));
    let dropped = state.store.add_drop(&workspace_id, &new).await?;
    Ok(InboxEntry::new(&state, dropped))
}

/// The entry of the Inbox that stands for the library itself, to be read like a drop: "Align everything". It is the one
/// that still waits, or a new one.
#[tauri::command]
pub async fn inbox_align(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<InboxEntry> {
    let dropped = state.store.library_drop(&workspace_id).await?;
    Ok(InboxEntry::new(&state, dropped))
}

/// Lets Claude Code read a drop, and keeps its proposals. How it goes is sent as `inbox:progress`. The code is
/// `busy` when it is being read already.
#[tauri::command]
pub async fn inbox_read(
    app: AppHandle,
    state: State<'_, AppState>,
    drop_id: String,
) -> AppResult<InboxDrop> {
    let id = drop_id.clone();
    let on_progress = move |progress: Progress| {
        let Progress {
            run_id,
            attempt,
            activity,
        } = progress;
        let event = InboxProgressEvent {
            drop_id: id.clone(),
            run_id,
            attempt,
            activity,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit inbox:progress");
        }
    };
    read_drop(&state, &drop_id, on_progress).await
}

/// [`inbox_read`] without the window. `on_progress` hears how it goes.
pub async fn read_drop(
    state: &AppState,
    drop_id: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<InboxDrop> {
    let ticket = state.runs.reserve_for(&reading_id(drop_id), Job::Reading);
    let ticket =
        ticket.ok_or_else(|| AppError::new("busy", "Claude Code is reading this already."))?;
    let claude = state.claude_path().await;
    let runner = ClaudeRunner::new(claude.ok_or_else(AppError::claude_missing)?);
    let inbox = Inbox::new(runner, state.store.clone(), state.data_dir());
    Ok(inbox.read(drop_id, follow(&ticket, on_progress)).await?)
}

/// Stops the reading of a drop. Does nothing when nobody reads it.
#[tauri::command]
pub async fn inbox_cancel(state: State<'_, AppState>, drop_id: String) -> AppResult<()> {
    state.runs.cancel(&reading_id(&drop_id));
    Ok(())
}

/// Stops the reading of a drop and waits until it has ended: what it used is recorded with the workspace.
pub(super) async fn end_reading(state: &AppState, drop_id: &str) -> AppResult<()> {
    let id = reading_id(drop_id);
    state.runs.cancel(&id);
    match state.runs.wait(&id, STOP_LIMIT).await {
        true => Ok(()),
        false => Err(AppError::new(
            "busy",
            "Claude Code does not stop reading. Try again in a moment.",
        )),
    }
}

/// Deletes a drop with its proposals. What was applied stays.
#[tauri::command]
pub async fn inbox_delete(state: State<'_, AppState>, drop_id: String) -> AppResult<()> {
    end_reading(&state, &drop_id).await?;
    Ok(state.store.delete_drop(&drop_id).await?)
}

/// A drop with its proposals, beside the library as it is now.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct OpenDrop {
    /// What was dropped, and whether it is being read.
    pub entry: InboxEntry,
    /// Its proposals.
    pub review: DropReview,
}

async fn open(state: &AppState, drop_id: &str) -> AppResult<OpenDrop> {
    let dropped = state.store.get_drop(drop_id).await?;
    Ok(OpenDrop {
        entry: InboxEntry::new(state, dropped),
        review: state.store.review_drop(drop_id).await?,
    })
}

/// One drop.
#[tauri::command]
pub async fn inbox_open(state: State<'_, AppState>, drop_id: String) -> AppResult<OpenDrop> {
    open(&state, &drop_id).await
}

/// Accepts or rejects a proposal, or opens it again.
#[tauri::command]
pub async fn inbox_decide(
    state: State<'_, AppState>,
    proposal_id: String,
    decision: ProposalState,
) -> AppResult<OpenDrop> {
    state.store.decide_proposal(&proposal_id, decision).await?;
    let drop_id = state.store.get_proposal(&proposal_id).await?.drop_id;
    open(&state, &drop_id).await
}

/// Accepts every open proposal that fits the library and starts no program.
#[tauri::command]
pub async fn inbox_accept_all(state: State<'_, AppState>, drop_id: String) -> AppResult<OpenDrop> {
    state.store.accept_open_proposals(&drop_id).await?;
    open(&state, &drop_id).await
}

/// Keeps a proposal as the user changed it. Where it comes from stays as it was.
#[tauri::command]
pub async fn inbox_edit(
    state: State<'_, AppState>,
    proposal_id: String,
    draft: ProposalDraft,
) -> AppResult<OpenDrop> {
    let changed = edit_proposal(&state.store, &proposal_id, draft).await?;
    open(&state, &changed.drop_id).await
}

/// A project as it would be with the accepted proposals in the library.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct InboxProject {
    /// The project. Its stamp also holds after the proposals are in the library, when nothing else changed.
    pub library: ProjectLibraryState,
    /// How many of its files would change without these proposals too.
    pub waiting: usize,
}

/// Every project of a workspace as it would be with the accepted proposals of a drop. Nothing is changed.
#[tauri::command]
pub async fn inbox_projects(
    state: State<'_, AppState>,
    drop_id: String,
) -> AppResult<Vec<InboxProject>> {
    let workspace_id = state.store.get_drop(&drop_id).await?.workspace_id;
    let items = state.store.library_after_drop(&drop_id).await?;
    let mut all = Vec::new();
    for project in state.store.list_projects(&workspace_id).await? {
        let found = look_ahead(&state, &project, &items).await;
        all.push(found.unwrap_or_else(|e| InboxProject {
            library: ProjectLibraryState::failed(&project, e),
            waiting: 0,
        }));
    }
    Ok(all)
}

async fn look_ahead(
    state: &AppState,
    project: &Project,
    items: &[LibraryItem],
) -> Result<InboxProject, LibraryError> {
    let library = ProjectLibrary::new(&state.store, project);
    // The one of today comes first: it notes what is there already, and the stamp counts that.
    let today = library.look().await?;
    let then = library.look_with(items).await?;
    Ok(InboxProject {
        library: state_of(state, project, items, &then).await?,
        waiting: today.files.iter().filter(|f| f.is_changed()).count(),
    })
}

/// One file of a project now, and with the accepted proposals of a drop.
#[tauri::command]
pub async fn inbox_file(
    state: State<'_, AppState>,
    drop_id: String,
    project_id: String,
    path: String,
) -> AppResult<LibraryFileTexts> {
    let project = state.store.get_project(&project_id).await?;
    let items = state.store.library_after_drop(&drop_id).await?;
    let library = ProjectLibrary::new(&state.store, &project);
    texts_of(library.look_with(&items).await?, &path)
}

/// Takes every accepted proposal of a drop over as one change. `stamp` is that of the review the user saw. Files
/// in the projects change with `library_apply`.
#[tauri::command]
pub async fn inbox_apply(
    state: State<'_, AppState>,
    drop_id: String,
    stamp: String,
) -> AppResult<OpenDrop> {
    state.store.apply_drop(&drop_id, &stamp).await?;
    open(&state, &drop_id).await
}

/// The work that a project was asked for in the Inbox and that is not planned yet, oldest first.
#[tauri::command]
pub async fn inbox_task_drafts(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<TaskDraft>> {
    Ok(state.store.list_task_drafts(&project_id).await?)
}

/// Deletes the draft of a task.
#[tauri::command]
pub async fn inbox_delete_task_draft(state: State<'_, AppState>, id: String) -> AppResult<()> {
    Ok(state.store.delete_task_draft(&id).await?)
}
