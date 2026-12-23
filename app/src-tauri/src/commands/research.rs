//! What research found out: its documents, to read and to change.

use lodestone_domain::research::in_short;
use lodestone_planner::documents::{Documents, OpenDocument};
use serde::Serialize;
use tauri::State;

use super::documents::{versions_of, PlanDocument, PlanDocumentVersion};
use crate::error::AppResult;
use crate::state::AppState;

/// A document of what research found out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ResearchDocument {
    /// Its id.
    pub id: String,
    /// Where its file is, relative to the project.
    pub path: String,
    /// Its title, as it is in the text now.
    pub title: String,
    /// What it says in short.
    pub short: String,
    /// The task that found it out. Nothing when that was deleted.
    pub task_id: Option<String>,
    /// The key of that task.
    pub task_key: Option<String>,
    /// The text and its version.
    pub document: PlanDocument,
}

/// What research found out in a project, the newest first, as its files are now.
#[tauri::command]
pub async fn research_documents(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ResearchDocument>> {
    let project = state.store.get_project(&project_id).await?;
    let tasks = state.store.list_tasks(&project_id).await?;
    let found = Documents::new(&state.store, &project).research().await?;
    let mut all = Vec::with_capacity(found.len());
    for (open, task_id) in found.into_iter().rev() {
        let (title, short) = in_short(open.content.as_deref().unwrap_or_default());
        let task = tasks.iter().find(|t| Some(&t.id) == task_id.as_ref());
        all.push(ResearchDocument {
            id: open.document.id.clone(),
            path: open.document.path.clone(),
            title,
            short,
            task_key: task.map(|t| t.key.clone()),
            task_id,
            document: PlanDocument::of_research(open),
        });
    }
    Ok(all)
}

/// Saves the user's text of such a document. `version` as in [`super::documents::plan_save_document`].
#[tauri::command]
pub async fn research_save(
    state: State<'_, AppState>,
    project_id: String,
    document_id: String,
    content: String,
    version: i64,
) -> AppResult<PlanDocument> {
    let project = state.store.get_project(&project_id).await?;
    let document = Documents::new(&state.store, &project)
        .save_research(&document_id, &content, version)
        .await?;
    Ok(PlanDocument::of_research(OpenDocument {
        document,
        content: Some(content),
    }))
}

/// Every version of such a document, newest first.
#[tauri::command]
pub async fn research_versions(
    state: State<'_, AppState>,
    project_id: String,
    document_id: String,
) -> AppResult<Vec<PlanDocumentVersion>> {
    let known = state.store.research_documents(&project_id).await?;
    if !known.iter().any(|(d, _)| d.id == document_id) {
        return Ok(vec![]);
    }
    versions_of(&state.store, &document_id).await
}
