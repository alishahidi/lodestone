//! Commands for the written plan: its documents, their history, and its roadmap.

use lodestone_domain::plan::Roadmap;
use lodestone_domain::{DocumentKind, JobSize, PlanDraft};
use lodestone_planner::answer::read_roadmap;
use lodestone_planner::documents::{file_name, Documents, OpenDocument, TEXTS};
use lodestone_planner::write::Written;
use lodestone_store::Store;
use serde::Serialize;
use tauri::{AppHandle, State};

use super::plan::{announce, require_open_draft, Planning, Progress};
use crate::active_runs::Job;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The documents that were just written.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct WrittenPlan {
    /// The request it belongs to, as it is now.
    pub draft: PlanDraft,
    /// Files the user changed during the run. Theirs stayed; the new text is in the history.
    pub kept: Vec<String>,
}

impl From<Written> for WrittenPlan {
    fn from(w: Written) -> Self {
        Self {
            draft: w.draft,
            kept: w.kept.into_iter().map(Into::into).collect(),
        }
    }
}

/// One Markdown document of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PlanDocument {
    /// Which one.
    pub kind: DocumentKind,
    /// File name, e.g. `PRD.md`.
    pub name: String,
    /// The version of the file. A change is saved only when this is still the latest one.
    pub version: i64,
    /// The text, or nothing when the file was deleted.
    pub content: Option<String>,
    /// When this version was saved or noticed.
    pub updated_at: i64,
}

impl PlanDocument {
    fn new(open: OpenDocument) -> AppResult<Self> {
        Ok(Self {
            kind: open.document.kind,
            name: file_name(open.document.kind)?.into(),
            version: open.document.version,
            content: open.content,
            updated_at: open.document.updated_at,
        })
    }
}

impl PlanDocument {
    /// A document of what research found out. Its name is that of its file.
    pub(super) fn of_research(open: OpenDocument) -> Self {
        let name = open.document.path.rsplit('/').next().unwrap_or_default();
        Self {
            kind: open.document.kind,
            name: name.into(),
            version: open.document.version,
            content: open.content,
            updated_at: open.document.updated_at,
        }
    }
}

/// The written plan, as its files are now.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct WrittenDocuments {
    /// The Markdown documents that exist.
    pub documents: Vec<PlanDocument>,
    /// The roadmap, when its file is there and right.
    pub roadmap: Option<Roadmap>,
    /// The version of the roadmap's file. Only this one can be approved.
    pub roadmap_version: Option<i64>,
    /// What is wrong with the roadmap's file.
    pub roadmap_problems: Vec<String>,
}

/// One saved version of a document.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct PlanDocumentVersion {
    /// Version number, from 1.
    pub version: i64,
    /// The whole text.
    pub content: String,
    /// When it was saved.
    pub created_at: i64,
}

/// Writes `RULES.md`, `PRD.md` and `ARCHITECTURE.md` for the sized request.
#[tauri::command]
pub async fn plan_write_documents(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<WrittenPlan> {
    let on_progress = announce(app, project_id.clone());
    write_documents(&state, &project_id, on_progress).await
}

/// [`plan_write_documents`] without the window. `on_progress` as in [`super::plan::size_request`].
pub async fn write_documents(
    state: &AppState,
    project_id: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<WrittenPlan> {
    let planning = Planning::start(state, project_id, Job::Planning).await?;
    let draft = require_open_draft(state, project_id).await?;
    let written = planning
        .planner
        .write_documents(&planning.project, &draft, planning.on_event(on_progress))
        .await?;
    Ok(written.into())
}

/// Writes the roadmap from the documents as they are now.
#[tauri::command]
pub async fn plan_write_roadmap(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<PlanDraft> {
    let on_progress = announce(app, project_id.clone());
    write_roadmap(&state, &project_id, on_progress).await
}

/// [`plan_write_roadmap`] without the window. `on_progress` as in [`super::plan::size_request`].
pub async fn write_roadmap(
    state: &AppState,
    project_id: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<PlanDraft> {
    let planning = Planning::start(state, project_id, Job::Planning).await?;
    let draft = require_open_draft(state, project_id).await?;
    let on_event = planning.on_event(on_progress);
    let planner = &planning.planner;
    Ok(planner
        .write_roadmap(&planning.project, &draft, on_event)
        .await?)
}

/// Reads the plan's files. What was changed outside Lodestone gets a version in the history.
#[tauri::command]
pub async fn plan_documents(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<WrittenDocuments> {
    let project = state.store.get_project(&project_id).await?;
    let files = Documents::new(&state.store, &project);
    let mut documents = Vec::new();
    for kind in TEXTS {
        if let Some(open) = files.open(kind).await? {
            documents.push(PlanDocument::new(open)?);
        }
    }
    let draft = state.store.get_plan_draft(&project_id).await?;
    let size = draft.map_or(JobSize::Large, |d| d.size_to_check());
    let roadmap = files.open(DocumentKind::Roadmap).await?;
    let roadmap_version = roadmap.as_ref().map(|open| open.document.version);
    let read = roadmap
        .and_then(|open| open.content)
        .map(|json| read_roadmap(&json, size));
    let (roadmap, roadmap_problems) = match read {
        None => (None, vec![]),
        Some(Ok(roadmap)) => (Some(roadmap), vec![]),
        Some(Err(rejected)) => (None, rejected.reasons),
    };
    Ok(WrittenDocuments {
        documents,
        roadmap,
        roadmap_version,
        roadmap_problems,
    })
}

/// Only the Markdown documents are read and edited one by one.
fn require_text(kind: DocumentKind) -> AppResult<()> {
    if TEXTS.contains(&kind) {
        return Ok(());
    }
    Err(AppError::new(
        "invalid",
        format!("The document {kind} cannot be edited here."),
    ))
}

/// Saves the user's text. `version` is the one they started from; the code is `changed` when the
/// document has a newer one.
#[tauri::command]
pub async fn plan_save_document(
    state: State<'_, AppState>,
    project_id: String,
    kind: DocumentKind,
    content: String,
    version: i64,
) -> AppResult<PlanDocument> {
    require_text(kind)?;
    let project = state.store.get_project(&project_id).await?;
    let document = Documents::new(&state.store, &project)
        .save(kind, &content, version)
        .await?;
    PlanDocument::new(OpenDocument {
        document,
        content: Some(content),
    })
}

/// Every version of a document, newest first.
#[tauri::command]
pub async fn plan_document_versions(
    state: State<'_, AppState>,
    project_id: String,
    kind: DocumentKind,
) -> AppResult<Vec<PlanDocumentVersion>> {
    require_text(kind)?;
    let project = state.store.get_project(&project_id).await?;
    let Some(open) = Documents::new(&state.store, &project).open(kind).await? else {
        return Ok(vec![]);
    };
    versions_of(&state.store, &open.document.id).await
}

/// Every version of the document with this id, newest first.
pub(super) async fn versions_of(store: &Store, id: &str) -> AppResult<Vec<PlanDocumentVersion>> {
    let versions = store.list_document_versions(id).await?;
    Ok(versions
        .into_iter()
        .map(|v| PlanDocumentVersion {
            version: v.version,
            content: v.content,
            created_at: v.created_at,
        })
        .collect())
}
