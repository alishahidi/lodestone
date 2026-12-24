//! Approves a written plan: its roadmap is read from the project once more and becomes tasks.

use lodestone_domain::{BranchChoice, DocumentKind, PlanDraft, Project};
use lodestone_store::{Store, StoreError};

use crate::answer::{read_roadmap, Rejected};
use crate::documents::{DocumentError, Documents};

/// Why a plan was not approved. No task was created.
#[derive(Debug, thiserror::Error)]
pub enum ApprovalError {
    /// The file is gone, or was never written.
    #[error("This plan has no roadmap yet.")]
    NoRoadmap,
    /// The file is not the one the user saw.
    #[error("The roadmap has changed since you read it. Look at it again, then approve it.")]
    Changed,
    /// The file cannot be used.
    #[error(transparent)]
    Broken(#[from] Rejected),
    /// A file could not be read.
    #[error(transparent)]
    Document(#[from] DocumentError),
    /// The database refused the plan or failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Creates the milestones and tasks of `draft`. `seen` is the version of the roadmap the user read, and `branch` where its
/// commits go.
pub async fn approve(
    store: &Store,
    project: &Project,
    draft: &PlanDraft,
    seen: i64,
    branch: Option<&BranchChoice>,
) -> Result<PlanDraft, ApprovalError> {
    let documents = Documents::new(store, project);
    // Notes what was changed outside Lodestone, so that the store sees a document newer than the roadmap.
    documents.texts_for(draft).await?;
    let open = documents.open(DocumentKind::Roadmap).await?;
    let (version, json) = open
        .and_then(|open| Some((open.document.version, open.content?)))
        .ok_or(ApprovalError::NoRoadmap)?;
    if version != seen {
        return Err(ApprovalError::Changed);
    }
    let roadmap = read_roadmap(&json, draft.size_to_check())?;
    let made = store.approve_plan_on(&project.id, &roadmap, version, branch);
    Ok(made.await?)
}
