//! `plan_*` commands: the request a project is planning, its size, and the questions about it.

use lodestone_domain::{JobSize, PlanDraft, Project, Run};
use lodestone_planner::run::Planner;
use lodestone_runner::{Canceller, ClaudeRunner};
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::active_runs::RunTicket;
use crate::error::{AppError, AppResult};
use crate::events::PlanTryEvent;
use crate::state::AppState;

/// The id of a project's planning in [`crate::active_runs::ActiveRuns`]: one at a time per project.
fn planning_id(project_id: &str) -> String {
    format!("plan-{project_id}")
}

/// Makes sure that nothing else plans the project until the ticket is dropped.
pub(super) fn reserve_planning(state: &AppState, project_id: &str) -> AppResult<RunTicket> {
    state
        .runs
        .reserve(&planning_id(project_id))
        .ok_or_else(being_planned)
}

fn being_planned() -> AppError {
    AppError::new("busy", "This project is already being planned.")
}

/// Refuses to change what a run is working from.
fn require_idle(state: &AppState, project_id: &str) -> AppResult<()> {
    if state.runs.is_active(&planning_id(project_id)) {
        return Err(being_planned());
    }
    Ok(())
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

/// Tells the window about each try, as `plan:try`.
pub(super) fn announce(app: AppHandle, project_id: String) -> impl FnMut(u32) + Send {
    move |attempt| {
        let event = PlanTryEvent {
            project_id: project_id.clone(),
            attempt,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit plan:try");
        }
    }
}

/// A project that is being planned. No other planning of it can start until this is dropped.
pub(super) struct Planning {
    pub(super) project: Project,
    pub(super) planner: Planner<ClaudeRunner>,
    ticket: RunTicket,
}

impl Planning {
    pub(super) async fn start(state: &AppState, project_id: &str) -> AppResult<Self> {
        let project = state.store.get_project(project_id).await?;
        let ticket = reserve_planning(state, project_id)?;
        let claude = state
            .claude_path()
            .await
            .ok_or_else(AppError::claude_missing)?;
        let runner = ClaudeRunner::new(claude);
        Ok(Self {
            project,
            planner: Planner::new(runner, state.store.clone(), state.data_dir()),
            ticket,
        })
    }

    /// What a planner calls when a run starts: makes it possible to cancel it, and counts the tries.
    pub(super) fn on_start<'a>(
        &'a self,
        mut on_try: impl FnMut(u32) + Send + 'a,
    ) -> impl FnMut(&Run, Canceller) + Send + 'a {
        let mut attempt = 0;
        move |_, canceller| {
            self.ticket.started(canceller);
            attempt += 1;
            on_try(attempt);
        }
    }
}

/// Asks Claude Code how big a request is and keeps the answer. Each try is sent as `plan:try`.
#[tauri::command]
pub async fn plan_size_request(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    request: String,
) -> AppResult<PlanDraft> {
    let on_try = announce(app, project_id.clone());
    size_request(&state, &project_id, &request, on_try).await
}

/// [`plan_size_request`] without the window. `on_try` gets 1, and 2 when Claude Code is asked again.
pub async fn size_request(
    state: &AppState,
    project_id: &str,
    request: &str,
    on_try: impl FnMut(u32) + Send,
) -> AppResult<PlanDraft> {
    let request = request.trim();
    if request.is_empty() {
        return Err(AppError::new(
            "invalid",
            "Write what you want to build or change first.",
        ));
    }
    let planning = Planning::start(state, project_id).await?;
    let answer = planning
        .planner
        .size(&planning.project, request, planning.on_start(on_try))
        .await?;
    Ok(state
        .store
        .save_plan_draft(project_id, request, &answer)
        .await?)
}

/// Asks what must be known before the sized request can be planned, and keeps the questions.
#[tauri::command]
pub async fn plan_ask_questions(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<PlanDraft> {
    let on_try = announce(app, project_id.clone());
    ask_questions(&state, &project_id, on_try).await
}

/// [`plan_ask_questions`] without the window. `on_try` as in [`size_request`].
pub async fn ask_questions(
    state: &AppState,
    project_id: &str,
    on_try: impl FnMut(u32) + Send,
) -> AppResult<PlanDraft> {
    let planning = Planning::start(state, project_id).await?;
    let draft = require_open_draft(state, project_id).await?;
    let on_start = planning.on_start(on_try);
    let answer = planning
        .planner
        .questions(&planning.project, &draft.request, on_start)
        .await?;
    Ok(state
        .store
        .save_plan_questions(project_id, &answer.questions)
        .await?)
}

/// The project's sized request, without which there is nothing to plan.
pub(super) async fn require_draft(state: &AppState, project_id: &str) -> AppResult<PlanDraft> {
    let draft = state.store.get_plan_draft(project_id).await?;
    draft.ok_or_else(|| AppError::new("not_found", "This project has no sized request."))
}

/// Like [`require_draft`], but refuses an approved one before a run spends tokens on it.
pub(super) async fn require_open_draft(state: &AppState, project_id: &str) -> AppResult<PlanDraft> {
    let draft = require_draft(state, project_id).await?;
    if draft.approved_at.is_some() {
        return Err(AppError::new(
            "invalid",
            "This plan is approved and can no longer be changed.",
        ));
    }
    Ok(draft)
}

/// Keeps the user's answer to a question, counted from 0.
#[tauri::command]
pub async fn plan_answer(
    state: State<'_, AppState>,
    project_id: String,
    index: u32,
    answer: String,
) -> AppResult<PlanDraft> {
    require_idle(&state, &project_id)?;
    Ok(state
        .store
        .answer_plan_question(&project_id, index as usize, &answer)
        .await?)
}

/// Changes the size to plan for.
#[tauri::command]
pub async fn plan_set_size(
    state: State<'_, AppState>,
    project_id: String,
    size: JobSize,
) -> AppResult<PlanDraft> {
    require_idle(&state, &project_id)?;
    Ok(state.store.set_plan_size(&project_id, size).await?)
}

/// Stops the planning run of a project. Does nothing when there is none.
#[tauri::command]
pub async fn plan_cancel(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    cancel_planning(&state, &project_id);
    Ok(())
}
