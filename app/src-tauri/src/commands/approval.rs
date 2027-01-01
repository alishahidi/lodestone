//! Commands for approving a plan, and for the tasks it became.

use std::collections::HashMap;

use lodestone_domain::{
    BranchChoice, DocumentKind, JobSize, Milestone, PlanDraft, Project, Task, TaskWay,
};
use lodestone_orchestrator::run::TaskError;
use lodestone_orchestrator::schedule::WorkEvent;
use lodestone_planner::approve::approve;
use lodestone_planner::documents::Documents;
use serde::Serialize;
use tauri::{AppHandle, State};

use super::branches::{prepare, undo};
use super::documents::write_roadmap;
use super::plan::{announce as announce_plan, require_draft, reserve_planning, Progress};
use super::task::{announce as announce_work, start_work, task_loop};
use super::walks::end_plans;
use crate::error::{AppError, AppResult};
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
/// the user saw; the code is `changed` when the file has another one. Finished work comes into the
/// user's folder, on `branch`, or on the one that is checked out there.
#[tauri::command]
pub async fn plan_approve(
    state: State<'_, AppState>,
    project_id: String,
    roadmap_version: i64,
    branch: Option<BranchChoice>,
) -> AppResult<PlanDraft> {
    let project = state.store.get_project(&project_id).await?;
    // No run may write the plan at the same time.
    let _ticket = reserve_planning(&state, &project_id)?;
    let draft = require_draft(&state, &project_id).await?;
    approve_on(&state, &project, &draft, roadmap_version, branch).await
}

/// Approves a plan for `branch`, which is made when it is new, and checked out.
async fn approve_on(
    state: &AppState,
    project: &Project,
    draft: &PlanDraft,
    version: i64,
    branch: Option<BranchChoice>,
) -> AppResult<PlanDraft> {
    let place = prepare(state, project, branch).await?;
    let choice = place.as_ref().map(|p| &p.choice);
    match approve(&state.store, project, draft, version, choice).await {
        Ok(draft) => {
            // The plan is approved, whatever its talk says about it.
            if let Err(e) = end_plans(state, &project.id, None).await {
                tracing::warn!(error = %e.message, "the talk of a plan was not ended");
            }
            Ok(draft)
        }
        Err(e) => {
            undo(state, project, place).await;
            Err(e.into())
        }
    }
}

/// Drafts the one task of a small request, and does it at once, without asking for approval.
#[tauri::command]
pub async fn plan_run_now(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<PlanDraft> {
    let on_progress = announce_plan(app.clone(), project_id.clone());
    let on_event = announce_work(app, project_id.clone());
    run_now(&state, &project_id, on_progress, on_event).await
}

/// [`plan_run_now`] without the window. `on_progress` hears how the drafting goes, `on_event` how
/// the work does.
pub async fn run_now(
    state: &AppState,
    project_id: &str,
    on_progress: impl FnMut(Progress) + Send,
    on_event: impl Fn(WorkEvent) + Send + Sync + 'static,
) -> AppResult<PlanDraft> {
    let project = state.store.get_project(project_id).await?;
    // Known before any tokens are spent.
    if project.trusted_at.is_none() {
        return Err(TaskError::NotTrusted.into());
    }
    if require_draft(state, project_id).await?.size != JobSize::Small {
        let why = "Only a small request runs without your approval.";
        return Err(AppError::new("invalid", why));
    }
    write_roadmap(state, project_id, on_progress).await?;
    let approved = {
        let _ticket = reserve_planning(state, project_id)?;
        let draft = require_draft(state, project_id).await?;
        let documents = Documents::new(&state.store, &project);
        let roadmap = documents.open(DocumentKind::Roadmap).await?;
        let version = roadmap.map_or(0, |open| open.document.version);
        approve_on(state, &project, &draft, version, None).await?
    };
    start_work(state, project_id, on_event).await?;
    Ok(approved)
}

/// Makes one task of a request and does it at once: without sizing, questions and a plan.
#[tauri::command]
pub async fn request_do(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    request: String,
    way: TaskWay,
    branch: Option<BranchChoice>,
) -> AppResult<Task> {
    let on_event = announce_work(app, project_id.clone());
    do_request(&state, &project_id, &request, way, branch, on_event).await
}

/// [`request_do`] without the window.
pub async fn do_request(
    state: &AppState,
    project_id: &str,
    request: &str,
    way: TaskWay,
    branch: Option<BranchChoice>,
    on_event: impl Fn(WorkEvent) + Send + Sync + 'static,
) -> AppResult<Task> {
    if !way.is_alone() {
        return Err(AppError::new("invalid", "A plan has to be written first."));
    }
    let project = state.store.get_project(project_id).await?;
    if project.trusted_at.is_none() {
        return Err(TaskError::NotTrusted.into());
    }
    let tasks = task_loop(state).await?;
    let place = prepare(state, &project, branch).await?;
    let choice = place.as_ref().map(|p| &p.choice);
    let made = state.store.add_request_on(project_id, request, way, choice);
    let task = match made.await {
        Ok(task) => task,
        Err(e) => {
            undo(state, &project, place).await;
            return Err(e.into());
        }
    };
    if let Err(e) = state.work.start_request(tasks, &task, on_event).await {
        // The words are still in the box, so nothing is lost.
        state.store.take_back_request(&task).await?;
        undo(state, &project, place).await;
        return Err(e.into());
    }
    Ok(task)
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
