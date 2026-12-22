//! `plan_*` commands: the request a project is planning, and its size.

use lodestone_domain::{JobSize, PlanDraft};
use lodestone_planner::run::Planner;
use lodestone_runner::ClaudeRunner;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::error::{AppError, AppResult};
use crate::events::PlanTryEvent;
use crate::state::AppState;

/// The id of a project's planning in [`crate::active_runs::ActiveRuns`]: one at a time per project.
fn planning_id(project_id: &str) -> String {
    format!("plan-{project_id}")
}

/// Stops a project's planning run, if there is one.
pub(crate) fn cancel_planning(state: &AppState, project_id: &str) {
    if state.runs.cancel(&planning_id(project_id)) {
        tracing::info!(project_id, "planning cancelled");
    }
}

/// The request a project is planning, once it is sized.
#[tauri::command]
pub async fn plan_get(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Option<PlanDraft>> {
    state.store.get_project(&project_id).await?;
    Ok(state.store.get_plan_draft(&project_id).await?)
}

/// Asks Claude Code how big a request is and keeps the answer. Each try is sent as `plan:try`.
#[tauri::command]
pub async fn plan_size_request(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    request: String,
) -> AppResult<PlanDraft> {
    let announce = |attempt| {
        let event = PlanTryEvent {
            project_id: project_id.clone(),
            attempt,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit plan:try");
        }
    };
    size_request(&state, &project_id, &request, announce).await
}

/// [`plan_size_request`] without the window. `on_try` gets 1, and 2 when Claude Code is asked again.
pub async fn size_request(
    state: &AppState,
    project_id: &str,
    request: &str,
    mut on_try: impl FnMut(u32) + Send,
) -> AppResult<PlanDraft> {
    let request = request.trim();
    if request.is_empty() {
        return Err(AppError::new(
            "invalid",
            "Write what you want to build or change first.",
        ));
    }
    let project = state.store.get_project(project_id).await?;
    let ticket = state
        .runs
        .reserve(&planning_id(project_id))
        .ok_or_else(|| AppError::new("invalid", "This project is already being planned."))?;
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;

    let planner = Planner::new(
        ClaudeRunner::new(claude),
        state.store.clone(),
        state.data_dir(),
    );
    let mut attempt = 0;
    let answer = planner
        .size(&project, request, |_, canceller| {
            ticket.started(canceller);
            attempt += 1;
            on_try(attempt);
        })
        .await?;
    Ok(state
        .store
        .save_plan_draft(project_id, request, &answer)
        .await?)
}

/// Changes the size to plan for.
#[tauri::command]
pub async fn plan_set_size(
    state: State<'_, AppState>,
    project_id: String,
    size: JobSize,
) -> AppResult<PlanDraft> {
    Ok(state.store.set_plan_size(&project_id, size).await?)
}

/// Stops the planning run of a project. Does nothing when there is none.
#[tauri::command]
pub async fn plan_cancel(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    cancel_planning(&state, &project_id);
    Ok(())
}
