//! Commands for approving a plan, and for the tasks it became.

use std::collections::HashMap;

use lodestone_domain::{Milestone, PlanDraft, Task};
use lodestone_planner::approve::approve;
use serde::Serialize;
use tauri::State;

use super::plan::{require_draft, reserve_planning};
use crate::error::AppResult;
use crate::state::AppState;

/// A milestone of the approved plan, with its tasks as they are now.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct ApprovedMilestone {
    /// The milestone.
    pub milestone: Milestone,
    /// Its tasks, in order.
    pub tasks: Vec<Task>,
}

/// Approves the written plan, so its milestones and tasks exist. `roadmap_version` is the version
/// the user saw; the code is `changed` when the file has another one.
#[tauri::command]
pub async fn plan_approve(
    state: State<'_, AppState>,
    project_id: String,
    roadmap_version: i64,
) -> AppResult<PlanDraft> {
    let project = state.store.get_project(&project_id).await?;
    // No run may write the plan at the same time.
    let _ticket = reserve_planning(&state, &project_id)?;
    let draft = require_draft(&state, &project_id).await?;
    Ok(approve(&state.store, &project, &draft, roadmap_version).await?)
}

/// The milestones and tasks of the approved plan. Empty when it is not approved.
#[tauri::command]
pub async fn plan_approved(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<ApprovedMilestone>> {
    let milestones = state.store.approved_milestones(&project_id).await?;
    let mut tasks: HashMap<String, Vec<Task>> = HashMap::new();
    for task in state.store.list_tasks(&project_id).await? {
        if let Some(milestone_id) = task.milestone_id.clone() {
            tasks.entry(milestone_id).or_default().push(task);
        }
    }
    Ok(milestones
        .into_iter()
        .map(|milestone| ApprovedMilestone {
            tasks: tasks.remove(&milestone.id).unwrap_or_default(),
            milestone,
        })
        .collect())
}
