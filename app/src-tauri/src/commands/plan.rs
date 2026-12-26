//! `plan_*` commands: the request a project is planning, its size, and the questions about it.

use lodestone_domain::{JobSize, PlanDraft, Project, Run, RunKind};
use lodestone_planner::run::{Planner, PlanningEvent};
use lodestone_runner::{Activity, ClaudeRunner};
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::active_runs::{Job, RunTicket};
use crate::error::{AppError, AppResult};
use crate::events::PlanProgressEvent;
use crate::state::AppState;

use super::task::STOP_LIMIT;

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

/// Stops a project's planning run and waits until it has ended: what it used until then is recorded
/// with its project, so that must still be there.
pub(super) async fn end_planning(state: &AppState, project_id: &str) -> AppResult<()> {
    cancel_planning(state, project_id);
    if !state.runs.wait(&planning_id(project_id), STOP_LIMIT).await {
        let why = "The planning of this project does not stop. Try again in a moment.";
        return Err(AppError::new("busy", why));
    }
    Ok(())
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

/// How far a step of the planning is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// The run. Its log is found by it.
    pub run_id: String,
    /// 1, or 2 when Claude Code is asked again.
    pub attempt: u32,
    /// What it is doing now.
    pub activity: Activity,
}

/// Tells the window how a step goes on, as `plan:progress`.
pub(super) fn announce(app: AppHandle, project_id: String) -> impl FnMut(Progress) + Send {
    move |progress| {
        let Progress {
            run_id,
            attempt,
            activity,
        } = progress;
        let event = PlanProgressEvent {
            project_id: project_id.clone(),
            run_id,
            attempt,
            activity,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit plan:progress");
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
    pub(super) async fn start(state: &AppState, project_id: &str, job: Job) -> AppResult<Self> {
        let project = state.store.get_project(project_id).await?;
        let ticket = state.runs.reserve_for(&planning_id(project_id), job);
        let ticket = ticket.ok_or_else(being_planned)?;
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

    /// What a planner calls during a run: see [`follow`].
    pub(super) fn on_event<'a>(
        &'a self,
        on_progress: impl FnMut(Progress) + Send + 'a,
    ) -> impl FnMut(PlanningEvent) + Send + 'a {
        follow(&self.ticket, on_progress)
    }
}

/// Makes it possible to cancel a run each time it starts, and passes on how it goes.
pub(super) fn follow<'a>(
    ticket: &'a RunTicket,
    mut on_progress: impl FnMut(Progress) + Send + 'a,
) -> impl FnMut(PlanningEvent) + Send + 'a {
    let mut attempt = 0;
    let mut run = String::new();
    move |event| {
        let activity = match event {
            PlanningEvent::Started {
                canceller, run_id, ..
            } => {
                run = run_id;
                ticket.started(canceller);
                attempt += 1;
                Activity::Thinking
            }
            PlanningEvent::Doing(activity) => activity,
            PlanningEvent::Step(_) | PlanningEvent::Heard(_) | PlanningEvent::Circles { .. } => {
                return
            }
        };
        on_progress(Progress {
            run_id: run.clone(),
            attempt,
            activity,
        });
    }
}

/// Asks Claude Code how big a request is and keeps the answer. How it goes is sent as `plan:progress`.
#[tauri::command]
pub async fn plan_size_request(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    request: String,
) -> AppResult<PlanDraft> {
    let on_progress = announce(app, project_id.clone());
    size_request(&state, &project_id, &request, on_progress).await
}

/// [`plan_size_request`] without the window. `on_progress` hears how it goes.
pub async fn size_request(
    state: &AppState,
    project_id: &str,
    request: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<PlanDraft> {
    let request = request.trim();
    if request.is_empty() {
        return Err(AppError::new(
            "invalid",
            "Write what you want to build or change first.",
        ));
    }
    let planning = Planning::start(state, project_id, Job::Sizing).await?;
    let answer = planning
        .planner
        .size(&planning.project, request, planning.on_event(on_progress))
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
    let on_progress = announce(app, project_id.clone());
    ask_questions(&state, &project_id, on_progress).await
}

/// [`plan_ask_questions`] without the window. `on_progress` as in [`size_request`].
pub async fn ask_questions(
    state: &AppState,
    project_id: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<PlanDraft> {
    let planning = Planning::start(state, project_id, Job::Planning).await?;
    let draft = require_open_draft(state, project_id).await?;
    let on_event = planning.on_event(on_progress);
    let answer = planning
        .planner
        .questions(&planning.project, &draft.request, on_event)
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

/// Keeps an answer in the user's own words. Without words, the question has no answer again.
#[tauri::command]
pub async fn plan_answer_own(
    state: State<'_, AppState>,
    project_id: String,
    index: u32,
    words: String,
) -> AppResult<PlanDraft> {
    require_idle(&state, &project_id)?;
    let answered = state
        .store
        .answer_in_own_words(&project_id, index as usize, &words);
    Ok(answered.await?)
}

/// Keeps what the user wants to say besides the questions. The next runs are told it word for word.
#[tauri::command]
pub async fn plan_set_notes(
    state: State<'_, AppState>,
    project_id: String,
    notes: String,
) -> AppResult<PlanDraft> {
    require_idle(&state, &project_id)?;
    Ok(state.store.set_plan_notes(&project_id, &notes).await?)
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

/// How many of the last runs of a project are looked through for one that planned.
const LAST_RUNS: i64 = 60;

/// The last run that looked into a request or planned it, so that its log can be read after it. `None` when there is none.
#[tauri::command]
pub async fn plan_last_run(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Option<Run>> {
    let runs = state.store.list_runs(&project_id, LAST_RUNS).await?;
    let plans = |run: &Run| matches!(run.kind, RunKind::Plan | RunKind::Route);
    Ok(runs
        .into_iter()
        .find(|run| run.task_id.is_none() && plans(run)))
}

/// Stops the planning run of a project. Does nothing when there is none.
#[tauri::command]
pub async fn plan_cancel(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    cancel_planning(&state, &project_id);
    Ok(())
}
