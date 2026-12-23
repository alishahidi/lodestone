//! The `report_get` command: what was done between two moments.

use lodestone_domain::{project_report, Effort, ProjectReport};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// What was done in a workspace, or in one of its projects.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct WorkReport {
    /// Each project, in the order of the workspace. Also those where nothing was done.
    pub projects: Vec<ProjectReport>,
    /// What belongs to no project: the Inbox, workspace tasks, and projects that were deleted. Without its time, which
    /// is not known of these. Empty in the report of one project.
    pub other: Effort,
}

/// Puts a report together for the time from `from` until just before `until`, of one project when `project_id` is given.
#[tauri::command]
pub async fn report_get(
    state: State<'_, AppState>,
    workspace_id: String,
    project_id: Option<String>,
    from: i64,
    until: i64,
) -> AppResult<WorkReport> {
    if until <= from {
        return Err(AppError::new(
            "invalid",
            "A report cannot end before it begins.",
        ));
    }
    let store = &state.store;
    let mut projects = store.list_projects(&workspace_id).await?;
    let mut other = Effort::default();
    if let Some(id) = &project_id {
        projects = vec![store.get_project(id).await?];
    } else {
        lodestone_budget::tell_apart(&mut projects);
        let spent = store.spent_without_project(&workspace_id, from, until);
        (other.tokens, other.cost_usd) = spent.await?;
    }
    let mut reports = Vec::with_capacity(projects.len());
    for project in projects {
        let tasks = store.list_tasks(&project.id).await?;
        let runs = store.runs_between(&project.id, from, until).await?;
        let done = store.tasks_done_between(&project.id, from, until).await?;
        reports.push(project_report(&project, &tasks, &runs, &done));
    }
    Ok(WorkReport {
        projects: reports,
        other,
    })
}
