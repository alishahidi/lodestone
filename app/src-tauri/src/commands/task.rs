//! Commands for working on tasks, and for the trust in a project that this needs.

use std::path::Path;

use lodestone_domain::{Project, Task};
use lodestone_git::Git;
use lodestone_orchestrator::detect;
use lodestone_orchestrator::run::{TaskEvent, TaskLoop, TaskStep};
use lodestone_orchestrator::stop::Stop;
use lodestone_planner::run::{Planner, PlanningEvent};
use lodestone_planner::templates::Template;
use lodestone_runner::{Activity, ClaudeRunner};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::error::{AppError, AppResult};
use crate::events::TaskProgressEvent;
use crate::state::AppState;

/// The id of a project's work in [`crate::active_runs::ActiveRuns`]: one task at a time.
fn work_id(project_id: &str) -> String {
    format!("tasks-{project_id}")
}

/// Stops the task a project is working on, if there is one.
pub(super) fn stop_tasks(state: &AppState, project_id: &str) {
    if state.runs.cancel(&work_id(project_id)) {
        tracing::info!(project_id, "task stopped");
    }
}

/// What a project would run on this computer, for the question whether the user trusts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TrustInfo {
    /// Its commands that install, build, test and lint, as they are now.
    pub commands: Vec<String>,
    /// It has settings for Claude Code, which can start programs.
    pub claude_settings: bool,
    /// Files with which it replaces Lodestone's own prompts.
    pub prompts: Vec<String>,
}

/// Looks up what a project would run. Runs nothing.
#[tauri::command]
pub async fn project_trust_info(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<TrustInfo> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let commands = detect::commands(root, &project.settings.verify, root);
    let has = |file: &str| root.join(file).exists();
    let prompts = Template::ALL.iter().map(|t| t.file_name());
    Ok(TrustInfo {
        commands: commands.into_iter().map(|c| c.line).collect(),
        claude_settings: has(".claude/settings.json") || has(".claude/settings.local.json"),
        prompts: prompts
            .map(|name| format!(".lodestone/prompts/{name}"))
            .filter(|file| has(file))
            .collect(),
    })
}

/// Keeps that the user trusts the project, so that its commands may run.
#[tauri::command]
pub async fn project_trust(state: State<'_, AppState>, project_id: String) -> AppResult<Project> {
    Ok(state.store.trust_project(&project_id).await?)
}

/// How the work on a task goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskProgress {
    /// The attempt, counted from 1.
    pub attempt: i64,
    /// The part of the work.
    pub step: TaskStep,
    /// What Claude Code is doing, when it runs.
    pub activity: Option<Activity>,
}

/// Works on a task until it is done or needs a person. How it goes is sent as `task:progress`.
#[tauri::command]
pub async fn task_run(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> AppResult<Task> {
    let project_id = state.store.get_task(&task_id).await?.project_id;
    let id = task_id.clone();
    let on_progress = move |progress: TaskProgress| {
        let event = TaskProgressEvent {
            project_id: project_id.clone(),
            task_id: id.clone(),
            attempt: progress.attempt,
            step: progress.step,
            activity: progress.activity,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit task:progress");
        }
    };
    run_task(&state, &task_id, on_progress).await
}

/// [`task_run`] without the window. `on_progress` hears how it goes.
pub async fn run_task(
    state: &AppState,
    task_id: &str,
    mut on_progress: impl FnMut(TaskProgress) + Send,
) -> AppResult<Task> {
    let project_id = state.store.get_task(task_id).await?.project_id;
    let id = work_id(&project_id);
    let ticket = state
        .runs
        .reserve(&id)
        .ok_or_else(|| AppError::new("busy", "Another task of this project is being worked on."))?;
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;
    let planner = Planner::new(
        ClaudeRunner::new(claude),
        state.store.clone(),
        state.data_dir(),
    );
    let stop = Stop::new(ticket.stop_signal());
    let mut now = TaskProgress {
        attempt: 1,
        step: TaskStep::Preparing,
        activity: None,
    };
    let on_event = |event| {
        match event {
            TaskEvent::Step(step, attempt) => {
                now = TaskProgress {
                    attempt,
                    step,
                    activity: None,
                };
            }
            TaskEvent::Run(PlanningEvent::Started { canceller }) => {
                ticket.started(canceller);
                now.activity = Some(Activity::Thinking);
            }
            TaskEvent::Run(PlanningEvent::Doing(activity)) => now.activity = Some(activity),
        }
        on_progress(now.clone());
    };
    Ok(TaskLoop::new(planner, Git)
        .run(task_id, &stop, on_event)
        .await?)
}

/// Stops the task a project is working on. It is ready again, and its work so far is kept in git.
#[tauri::command]
pub async fn task_stop(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    stop_tasks(&state, &project_id);
    Ok(())
}
