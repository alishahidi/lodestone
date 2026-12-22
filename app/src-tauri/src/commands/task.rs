//! Commands for working on tasks, and for the trust in a project that this needs.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::{Milestone, Project, Run, Task};
use lodestone_git::Git;
use lodestone_orchestrator::decide::patch_of;
use lodestone_orchestrator::detect;
use lodestone_orchestrator::recover::remove_worktrees;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::WorkEvent;
use lodestone_planner::run::Planner;
use lodestone_planner::templates::Template;
use lodestone_runner::{read_log, ClaudeRunner, LogPage, CANCEL_GRACE};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::error::{AppError, AppResult};
use crate::events::{TaskProgressEvent, WorkChangedEvent};
use crate::state::AppState;

/// A little longer than a task needs to be stopped the hard way.
const STOP_LIMIT: Duration = CANCEL_GRACE.saturating_add(Duration::from_secs(3));

/// Most bytes of a patch that are shown.
const MAX_PATCH: usize = 400_000;

/// Ends the work on a project that is about to be deleted, and removes the folders of its tasks.
pub(super) async fn end_work(state: &AppState, project_id: &str) -> AppResult<()> {
    state.work.stop(project_id).await?;
    if !state.work.wait(project_id, STOP_LIMIT).await {
        let why = "The work on this project does not stop. Try again in a moment.";
        return Err(AppError::new("busy", why));
    }
    let project = state.store.get_project(project_id).await?;
    remove_worktrees(&Git, state.data_dir(), &project, &[]).await;
    Ok(())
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

/// Works on the project's tasks until none is left, or goes on with it. How it goes is sent as
/// `task:progress` and `work:changed`.
#[tauri::command]
pub async fn project_start(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Project> {
    let tell = announce(app, project_id.clone());
    start_work(&state, &project_id, tell).await
}

/// Tells the window how the work on a project goes.
pub(super) fn announce(
    app: AppHandle,
    project_id: String,
) -> impl Fn(WorkEvent) + Send + Sync + 'static {
    move |event| {
        let project_id = project_id.clone();
        let sent = match event {
            WorkEvent::Changed => WorkChangedEvent { project_id }.emit(&app),
            WorkEvent::Progress { task_id, progress } => TaskProgressEvent {
                project_id,
                task_id,
                attempt: progress.attempt,
                step: progress.step,
                activity: progress.activity,
            }
            .emit(&app),
        };
        if let Err(e) = sent {
            tracing::warn!(error = %e, "failed to tell the window about the work");
        }
    }
}

/// [`project_start`] without the window. `on_event` hears how it goes.
pub async fn start_work(
    state: &AppState,
    project_id: &str,
    on_event: impl Fn(WorkEvent) + Send + Sync + 'static,
) -> AppResult<Project> {
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;
    let runner = ClaudeRunner::new(claude);
    let planner = Planner::new(runner, state.store.clone(), state.data_dir());
    let tasks = TaskLoop::new(planner, Git);
    Ok(state.work.start(tasks, project_id, on_event).await?)
}

/// Starts no other task of the project. Those that run finish.
#[tauri::command]
pub async fn project_pause(state: State<'_, AppState>, project_id: String) -> AppResult<Project> {
    Ok(state.work.pause(&project_id).await?)
}

/// Pauses the project and stops the tasks that run. They are ready again, and their work so far is
/// kept in git.
#[tauri::command]
pub async fn project_stop(state: State<'_, AppState>, project_id: String) -> AppResult<Project> {
    Ok(state.work.stop(&project_id).await?)
}

/// Makes a task ready again that needed a person. What they say about it goes into the next prompt.
/// Its project has to run for it to start.
#[tauri::command]
pub async fn task_retry(
    state: State<'_, AppState>,
    task_id: String,
    feedback: String,
) -> AppResult<Task> {
    Ok(state.work.retry(&task_id, &feedback).await?)
}

/// Leaves a task out. What waits for it can start without it.
#[tauri::command]
pub async fn task_skip(state: State<'_, AppState>, task_id: String) -> AppResult<Task> {
    Ok(state.work.skip(&Git, state.data_dir(), &task_id).await?)
}

/// Takes a task as done. What is in its folder becomes its commit.
#[tauri::command]
pub async fn task_accept(state: State<'_, AppState>, task_id: String) -> AppResult<Task> {
    Ok(state.work.accept(&Git, state.data_dir(), &task_id).await?)
}

/// A task with everything that was done for it.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct TaskDetail {
    /// The task.
    pub task: Task,
    /// Its runs, oldest first.
    pub runs: Vec<Run>,
    /// The branch its commit goes to.
    pub branch: String,
    /// How often Lodestone tries it before a person is needed.
    pub max_attempts: u32,
}

/// One task, for its drawer.
#[tauri::command]
pub async fn task_detail(state: State<'_, AppState>, task_id: String) -> AppResult<TaskDetail> {
    let task = state.store.get_task(&task_id).await?;
    let project = state.store.get_project(&task.project_id).await?;
    Ok(TaskDetail {
        runs: state.store.list_task_runs(&task_id).await?,
        branch: state.store.branch_for_task(&task).await?,
        max_attempts: project.settings.max_attempts,
        task,
    })
}

/// The change of a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TaskDiff {
    /// A patch, as git writes it.
    pub patch: String,
    /// The end is missing, because it is too long to show.
    pub cut: bool,
}

/// What a task changed: its commit, or what is in its folder now. `None` when it has neither.
#[tauri::command]
pub async fn task_diff(state: State<'_, AppState>, task_id: String) -> AppResult<Option<TaskDiff>> {
    let task = state.store.get_task(&task_id).await?;
    let patch = patch_of(&state.store, &Git, state.data_dir(), &task).await?;
    Ok(patch.map(|patch| shorten(patch, MAX_PATCH)))
}

/// Cuts a long patch after a whole line.
fn shorten(mut patch: String, most: usize) -> TaskDiff {
    let cut = patch.len() > most;
    if cut {
        let end = patch.as_bytes()[..most].iter().rposition(|b| *b == b'\n');
        patch.truncate(end.map_or(0, |at| at + 1));
    }
    TaskDiff { patch, cut }
}

/// What a run has written since `from`, which is `next` of the page before. Without it, the end of
/// the log. A run without a log has an empty one.
#[tauri::command]
pub async fn run_log(
    state: State<'_, AppState>,
    run_id: String,
    from: Option<i64>,
) -> AppResult<LogPage> {
    let run = state.store.get_run(&run_id).await?;
    let from = from.and_then(|at| u64::try_from(at).ok());
    let page = match &run.log_path {
        Some(path) => read_log(Path::new(path), from).await,
        None => Ok(LogPage::default()),
    };
    page.map_err(|e| {
        AppError::new("log", "The log of this run cannot be read.").with_details(e.to_string())
    })
}

/// Every task of a project, for its board.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct Board {
    /// The milestones of all its plans, in order.
    pub milestones: Vec<Milestone>,
    /// The tasks, by milestone and then by their place in it.
    pub tasks: Vec<Task>,
}

/// The project's board as it is now.
#[tauri::command]
pub async fn task_board(state: State<'_, AppState>, project_id: String) -> AppResult<Board> {
    state.store.get_project(&project_id).await?;
    Ok(Board {
        milestones: state.store.list_milestones(&project_id).await?,
        tasks: state.store.list_tasks(&project_id).await?,
    })
}

/// Puts tasks of one milestone in the order of `task_ids`. The first that is ready starts first.
#[tauri::command]
pub async fn task_reorder(
    state: State<'_, AppState>,
    project_id: String,
    task_ids: Vec<String>,
) -> AppResult<()> {
    Ok(state.store.reorder_tasks(&project_id, &task_ids).await?)
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn a_long_patch_ends_after_a_whole_line() {
        let short = shorten("+é\n+b\n".into(), 100);
        assert_eq!((short.patch.as_str(), short.cut), ("+é\n+b\n", false));
        // The limit is inside the é.
        let long = shorten("+a\n+é\n+b\n".into(), 5);
        assert_eq!((long.patch.as_str(), long.cut), ("+a\n", true));
        assert_eq!(shorten("é".repeat(9), 4).patch, "");
    }
}
