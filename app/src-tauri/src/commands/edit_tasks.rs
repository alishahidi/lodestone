//! Commands with which the user changes tasks by hand, before and after the plan is approved.

use lodestone_domain::plan::check::{check_one, PlanProblem};
use lodestone_domain::plan::{PlannedTask, Roadmap};
use lodestone_domain::{DocumentKind, PlanDraft, Task};
use lodestone_planner::answer::read_roadmap;
use lodestone_planner::documents::Documents;
use lodestone_store::{NewTask, TaskPatch};
use tauri::State;

use super::plan::{require_draft, reserve_planning};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

fn invalid(problems: &[PlanProblem]) -> AppError {
    let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
    AppError::new("invalid", lines.join("\n"))
}

/// Saves the tasks of a plan that is not approved, as the user changed them. `version` is the one they started from;
/// the code is `changed` when the file has a newer one.
#[tauri::command]
pub async fn plan_save_roadmap(
    state: State<'_, AppState>,
    project_id: String,
    roadmap: Roadmap,
    version: i64,
) -> AppResult<PlanDraft> {
    save_roadmap(&state, &project_id, roadmap, version).await
}

/// [`plan_save_roadmap`] without the window.
pub async fn save_roadmap(
    state: &AppState,
    project_id: &str,
    mut roadmap: Roadmap,
    version: i64,
) -> AppResult<PlanDraft> {
    let _ticket = reserve_planning(state, project_id)?;
    let project = state.store.get_project(project_id).await?;
    let draft = require_draft(state, project_id).await?;
    if draft.approved_at.is_some() || draft.roadmap_at.is_none() {
        let why = "Only a plan that waits for your approval can be changed here.";
        return Err(AppError::new("invalid", why));
    }
    roadmap.add_up();
    let text = format!("{:#}\n", serde_json::json!(roadmap));
    let any = lodestone_domain::JobSize::Large;
    read_roadmap(&text, any).map_err(|e| AppError::new("invalid", e.reasons.join("\n")))?;
    // First, so that a crash between the two never leaves a plan that cannot be read.
    let draft = state.store.set_own_roadmap(project_id).await?;
    Documents::new(&state.store, &project)
        .save(DocumentKind::Roadmap, &text, version)
        .await?;
    Ok(draft)
}

/// Changes a task that nobody works on, or adds one to a milestone when there is no `task_id`. What it depends on are the
/// ids of other tasks.
#[tauri::command]
pub async fn task_save(
    state: State<'_, AppState>,
    task_id: Option<String>,
    milestone_id: String,
    task: PlannedTask,
) -> AppResult<Task> {
    save_task(&state, task_id.as_deref(), &milestone_id, task).await
}

/// [`task_save`] without the window.
pub async fn save_task(
    state: &AppState,
    task_id: Option<&str>,
    milestone_id: &str,
    planned: PlannedTask,
) -> AppResult<Task> {
    let before = match task_id {
        Some(id) => Some(state.store.get_task(id).await?),
        None => None,
    };
    let mut problems = check_one(&planned);
    // A request that was done without a plan may change everything.
    let is_alone = before.as_ref().is_some_and(|t| t.way.is_alone());
    problems.retain(|p| !(is_alone && matches!(p, PlanProblem::ScopeTooWide { .. })));
    if is_alone && planned.description.trim().is_empty() {
        problems.retain(
            |p| !matches!(p, PlanProblem::Missing { field, .. } if *field == "description"),
        );
    }
    if is_alone && planned.token_estimate == 0 {
        problems.retain(|p| !matches!(p, PlanProblem::EstimateNotPositive { .. }));
    }
    if !problems.is_empty() {
        return Err(invalid(&problems));
    }
    let PlannedTask {
        id: _,
        title,
        description,
        tags,
        size,
        scope_paths,
        context_files,
        acceptance_criteria,
        depends_on,
        token_estimate,
    } = planned;
    let Some(before) = before else {
        let milestone = state.store.get_milestone(milestone_id).await?;
        let new = NewTask {
            project_id: milestone.project_id,
            milestone_id: Some(milestone.id),
            title,
            description,
            tags,
            size: Some(size),
            scope_paths,
            context_files,
            acceptance_criteria,
            depends_on,
            token_estimate,
            ..Default::default()
        };
        return Ok(state.work.add_task(&new).await?);
    };
    let patch = TaskPatch {
        title: Some(title),
        description: Some(description),
        tags: Some(tags),
        size: Some(size),
        scope_paths: Some(scope_paths),
        context_files: Some(context_files),
        acceptance_criteria: Some(acceptance_criteria),
        depends_on: Some(depends_on),
        token_estimate: Some(token_estimate),
        ..Default::default()
    };
    Ok(state.work.edit_task(&before.id, &patch).await?)
}

/// Deletes a task that nobody has worked on yet. The tasks that wait for it can start without it.
#[tauri::command]
pub async fn task_delete(state: State<'_, AppState>, task_id: String) -> AppResult<()> {
    Ok(state.work.delete_task(&task_id).await?)
}
