//! Commands for working on tasks, and for the trust in a project that this needs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lodestone_budget::is_over_estimate;
use lodestone_domain::packet::Packet;
use lodestone_domain::{
    critical_path, Answer, Checkpoint, CriticalPath, GoBack, LinkedTask, Milestone, Permission,
    Project, Run, RunKind, Task, TaskMessage, TaskStatus, TaskTimes,
};
use lodestone_git::Git;
use lodestone_orchestrator::checkpoints::checkpoints_of;
use lodestone_orchestrator::circles::{circles_of, Circles};
use lodestone_orchestrator::commands::COMMAND_LIMIT;
use lodestone_orchestrator::decide::patch_of;
use lodestone_orchestrator::detect;
use lodestone_orchestrator::guard::{rule_for, rules_beside, Programs, Rules};
use lodestone_orchestrator::recover::remove_worktrees;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::WorkEvent;
use lodestone_planner::run::Planner;
use lodestone_planner::templates::Template;
use lodestone_runner::{read_log, ClaudeRunner, LogPage, CANCEL_GRACE};
use lodestone_store::StoreError;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::commands::by_hand::refuse_while_with_you;
use crate::commands::ended::{ended_lately, EndedTask};
use crate::error::{AppError, AppResult};
use crate::events::{TaskProgressEvent, WorkChangedEvent};
use crate::state::AppState;

/// A little longer than a task needs to be stopped the hard way.
pub(super) const STOP_LIMIT: Duration = CANCEL_GRACE.saturating_add(Duration::from_secs(3));

/// Most bytes of a patch that are shown.
pub(super) const MAX_PATCH: usize = 400_000;

/// Ends the work on a project that is about to be deleted, and removes the folders of its tasks.
pub(super) async fn end_work(state: &AppState, project_id: &str) -> AppResult<()> {
    refuse_while_with_you(state, project_id).await?;
    state.work.stop(project_id).await?;
    if !state.work.wait(project_id, STOP_LIMIT).await {
        let why = "The work on this project does not stop. Try again in a moment.";
        return Err(AppError::new("busy", why));
    }
    // A terminal can have taken a task while the others ended.
    refuse_while_with_you(state, project_id).await?;
    let project = state.store.get_project(project_id).await?;
    remove_worktrees(&Git, state.data_dir(), &project, &[]).await;
    Ok(())
}

/// Stops the checks of several projects together in which this one takes part, before it is deleted. Gives their change
/// sets.
pub(super) async fn end_checks(state: &AppState, project_id: &str) -> AppResult<Vec<String>> {
    let ended = state.work.end_checks(project_id, STOP_LIMIT).await?;
    ended.ok_or_else(|| {
        let why = "Its contract tests do not stop. Try again in a moment.";
        AppError::new("busy", why)
    })
}

/// Checks what is left of these change sets together when that was not done. Nobody waits for it.
pub(super) fn check_what_is_left(state: &AppState, change_ids: Vec<String>) {
    let (work, data_dir) = (state.work.clone(), state.data_dir().to_owned());
    tauri::async_runtime::spawn(async move {
        for id in change_ids {
            let limit = COMMAND_LIMIT;
            let checked = work.check_change_when_over(&Git, &data_dir, &id, limit, || {});
            if let Err(e) = checked.await {
                tracing::warn!(error = %e, "the projects of a change set were not checked together");
            }
        }
    });
}

/// What a project would run on this computer, for the question whether the user trusts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct TrustInfo {
    /// Its commands that install, build, test and lint, as they are now.
    pub commands: Vec<String>,
    /// The user's own files that each folder of a task gets a copy of.
    pub copied_files: Vec<String>,
    /// It has settings for Claude Code, which can start programs.
    pub claude_settings: bool,
    /// The command of its dev server, when it is started for pictures of the screens.
    pub dev_server: Option<String>,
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
    let own = &project.settings.verify;
    let mut commands = detect::commands(root, own, root);
    commands.extend(detect::contract(root, own, root));
    let has = |file: &str| root.join(file).exists();
    let prompts = Template::ALL.iter().map(|t| t.file_name());
    let settings = &project.settings;
    let shows = settings.design_review && settings.design_screenshots;
    let dev_server = settings.dev_server.clone().filter(|_| shows);
    Ok(TrustInfo {
        copied_files: settings.copied_files.clone(),
        dev_server,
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
pub(crate) fn announce(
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
    let tasks = task_loop(state).await?;
    Ok(state.work.start(tasks, project_id, on_event).await?)
}

/// Goes on with a project after the user decided something about one of its tasks. A project that was started for some
/// tasks only starts no others.
#[tauri::command]
pub async fn project_go_on(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    task_id: String,
) -> AppResult<Project> {
    let tell = announce(app, project_id.clone());
    let tasks = task_loop(&state).await?;
    let work = &state.work;
    Ok(work.go_on(tasks, &project_id, Some(&task_id), tell).await?)
}

/// What works on tasks, with the user's own Claude Code.
pub(crate) async fn task_loop(state: &AppState) -> AppResult<TaskLoop<ClaudeRunner, Git>> {
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;
    let runner = ClaudeRunner::new(&claude);
    let planner = Planner::new(runner, state.store.clone(), state.data_dir());
    let programs = Programs::find().map_err(|why| AppError::new("incomplete", why))?;
    let tasks = TaskLoop::new(planner, Git).guarded(programs);
    Ok(tasks.proved(claude, state.proof.clone()))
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

/// Makes a task ready again that needed a person. What they say about it goes into the next prompt. With `keep`, the next
/// try goes on with the files of the last one.
/// Its project has to run for it to start.
#[tauri::command]
pub async fn task_retry(
    state: State<'_, AppState>,
    task_id: String,
    feedback: String,
    keep: bool,
) -> AppResult<Task> {
    if keep {
        let data = state.data_dir();
        let retried = state.work.retry_with_work(&Git, data, &task_id, &feedback);
        return Ok(retried.await?);
    }
    Ok(state.work.retry(&task_id, &feedback).await?)
}

/// Says something to the session that works on a task. It reads it after the step that runs now.
#[tauri::command]
pub async fn task_message(
    state: State<'_, AppState>,
    task_id: String,
    text: String,
) -> AppResult<TaskMessage> {
    Ok(state.work.say(&task_id, &text).await?)
}

/// Pauses a task: its session finishes the step that runs now, then stops. It can go on later.
#[tauri::command]
pub async fn task_pause(state: State<'_, AppState>, task_id: String) -> AppResult<()> {
    Ok(state.work.pause_task(&task_id).await?)
}

/// Makes a paused task ready to go on where it was. Its project has to run for it to start.
#[tauri::command]
pub async fn task_resume(state: State<'_, AppState>, task_id: String) -> AppResult<Task> {
    Ok(state.work.resume_task(&task_id).await?)
}

/// Ends the work on a task at once. It needs a person then, with `reason` as what they said.
#[tauri::command]
pub async fn task_cancel(
    state: State<'_, AppState>,
    task_id: String,
    reason: String,
) -> AppResult<()> {
    Ok(state.work.cancel_task(&task_id, &reason).await?)
}

/// Whether anything runs, or was paused with everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
pub struct AllWork {
    /// How many projects are worked on, in all workspaces. Also one that was paused while a task goes on
    /// to its end.
    pub running: usize,
    /// How many projects wait because everything was paused.
    pub paused: usize,
}

/// What "Pause all" and "Resume all" would change.
#[tauri::command]
pub async fn work_all(state: State<'_, AppState>) -> AppResult<AllWork> {
    Ok(AllWork {
        running: state.work.at_work().await?,
        paused: state.work.paused_with_all().await?.len(),
    })
}

/// Pauses every project, and each task after its step.
#[tauri::command]
pub async fn work_pause_all(state: State<'_, AppState>) -> AppResult<()> {
    state.work.pause_all().await?;
    Ok(())
}

/// Goes on with what [`work_pause_all`] paused. One project that cannot start does not hold up the
/// others; it stays paused, and the first reason is given.
#[tauri::command]
pub async fn work_resume_all(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let tasks = task_loop(&state).await?;
    let mut trouble = None;
    for id in state.work.paused_with_all().await? {
        let tell = announce(app.clone(), id.clone());
        if let Err(e) = state.work.go_on(tasks.clone(), &id, None, tell).await {
            trouble.get_or_insert(e);
        }
    }
    trouble.map_or(Ok(()), |e| Err(e.into()))
}

/// Leaves a task out. What waits for it can start without it.
#[tauri::command]
pub async fn task_skip(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> AppResult<Task> {
    let task = state.work.skip(&Git, state.data_dir(), &task_id).await?;
    check_together_after(app, &state, &task);
    Ok(task)
}

/// Takes a task as done. What is in its folder becomes its commit.
#[tauri::command]
pub async fn task_accept(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> AppResult<Task> {
    let task = state.work.accept(&Git, state.data_dir(), &task_id).await?;
    check_together_after(app, &state, &task);
    Ok(task)
}

/// Takes the finished work of a task out of the user's folder. What they changed themselves stays, and the work is kept.
#[tauri::command]
pub async fn task_take_out(state: State<'_, AppState>, task_id: String) -> AppResult<Task> {
    let project_id = state.store.get_task(&task_id).await?.project_id;
    state.work.follow_folder(&project_id, None).await?;
    Ok(state.work.take_out(&Git, &task_id).await?)
}

/// Puts work into the user's folder again that was taken out.
#[tauri::command]
pub async fn task_put_back(state: State<'_, AppState>, task_id: String) -> AppResult<Task> {
    Ok(state.work.put_in_again(&Git, &task_id).await?)
}

/// Checks the projects of a change set together when this task was its last open one. Nobody waits for that.
pub(crate) fn check_together_after(app: AppHandle, state: &AppState, task: &Task) {
    let (work, data_dir) = (state.work.clone(), state.data_dir().to_owned());
    let (task_id, tell) = (task.id.clone(), announce(app, task.project_id.clone()));
    tauri::async_runtime::spawn(async move {
        let on_change = || tell(WorkEvent::Changed);
        let checked = work.check_when_over(&Git, &data_dir, &task_id, COMMAND_LIMIT, on_change);
        if let Err(e) = checked.await {
            tracing::warn!(error = %e, "the projects of a change set were not checked together");
        }
    });
}

/// A task with everything that was done for it.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct TaskDetail {
    /// The task.
    pub task: Task,
    /// Its runs, oldest first.
    pub runs: Vec<Run>,
    /// The tasks of other projects that must be done first.
    pub needs_elsewhere: Vec<LinkedTask>,
    /// The tasks of other projects that wait for it.
    pub blocks_elsewhere: Vec<LinkedTask>,
    /// The branch its work is for. Empty while it has not begun on the one that is checked out then.
    pub branch: String,
    /// How often Lodestone tries it before a person is needed.
    pub max_attempts: u32,
    /// Tokens of all its runs, as budgets count them.
    pub tokens: i64,
    /// Whether that is far more than planned.
    pub over_estimate: bool,
    /// What its session wants to do and waits to be allowed.
    pub asks: Vec<Permission>,
    /// What the user said to its sessions, the oldest first.
    pub messages: Vec<TaskMessage>,
    /// Whether it was asked to pause and still finishes its step.
    pub pausing: bool,
    /// Whether it was cancelled and its session has not ended yet.
    pub cancelling: bool,
    /// What a research task found out last, while it is no document yet, or the answer to a question.
    pub found: Option<String>,
}

/// One task, for its drawer.
#[tauri::command]
pub async fn task_detail(state: State<'_, AppState>, task_id: String) -> AppResult<TaskDetail> {
    let task = state.store.get_task(&task_id).await?;
    let project = state.store.get_project(&task.project_id).await?;
    let mut runs = state.store.list_task_runs(&task_id).await?;
    runs.reverse();
    let used = state.store.tokens_by_task(&project.id).await?;
    let own = used.iter().find(|(id, _)| *id == task_id);
    let tokens = own.map_or(0, |(_, tokens)| *tokens);
    let mut asks = state.store.open_permissions().await?;
    asks.retain(|a| a.task_id == task_id);
    let (needs_elsewhere, blocks_elsewhere) = state.store.tasks_elsewhere(&task_id).await?;
    let is_document = task.status == TaskStatus::Done && !task.is_answer();
    let found = match task.is_research() && !is_document {
        true => state.store.research_note(&task_id).await?,
        false => None,
    };
    let branch = state.store.branch_for_task(&task).await?;
    Ok(TaskDetail {
        found: found.map(|note| note.text),
        needs_elsewhere,
        blocks_elsewhere,
        messages: state.store.list_messages(&task_id).await?,
        pausing: state.work.is_pausing(&task_id).await,
        cancelling: state.work.is_cancelling(&task_id).await,
        asks,
        runs,
        tokens,
        over_estimate: is_over_estimate(tokens, task.token_estimate),
        branch,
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
pub(super) fn shorten(mut patch: String, most: usize) -> TaskDiff {
    let cut = patch.len() > most;
    if cut {
        let end = patch.as_bytes()[..most].iter().rposition(|b| *b == b'\n');
        patch.truncate(end.map_or(0, |at| at + 1));
    }
    TaskDiff { patch, cut }
}

/// What the files of a task were after each step that changed them, the oldest first. Empty when there
/// is no folder with its work.
#[tauri::command]
pub async fn task_checkpoints(
    state: State<'_, AppState>,
    task_id: String,
) -> AppResult<Vec<Checkpoint>> {
    let task = state.store.get_task(&task_id).await?;
    Ok(checkpoints_of(&state.store, &Git, state.data_dir(), &task).await?)
}

/// Puts the files of a task back to one of its checkpoints, after its session was ended. How they are
/// now is kept as a checkpoint too. `prompt` is the new description of the task for [`GoBack::Retry`].
/// After a fork or a retry, its project has to run for it to start.
#[tauri::command]
pub async fn task_go_back(
    state: State<'_, AppState>,
    task_id: String,
    checkpoint_id: String,
    how: GoBack,
    prompt: Option<String>,
) -> AppResult<Task> {
    let (work, dir) = (&state.work, state.data_dir());
    let prompt = prompt.as_deref();
    let task = work.go_back(&Git, dir, &task_id, &checkpoint_id, how, prompt);
    Ok(task.await?)
}

/// What a run has written since `from`, which is `next` of the page before. Without it, the end of
/// the log. A run without a log has an empty one.
#[tauri::command]
pub async fn run_log(
    state: State<'_, AppState>,
    run_id: String,
    from: Option<i64>,
) -> AppResult<LogPage> {
    let path = match state.store.get_run(&run_id).await {
        Ok(run) => run.log_path,
        Err(StoreError::NotFound { .. }) => state.store.workspace_run_log(&run_id).await?,
        Err(e) => return Err(e.into()),
    };
    let from = from.and_then(|at| u64::try_from(at).ok());
    let page = match &path {
        Some(path) => read_log(Path::new(path), from).await,
        None => Ok(LogPage::default()),
    };
    page.map_err(|e| {
        AppError::new("log", "The log of this run cannot be read.").with_details(e.to_string())
    })
}

/// What the session of a run was told. `None` when it was not kept, as for a review.
#[tauri::command]
pub async fn run_packet(state: State<'_, AppState>, run_id: String) -> AppResult<Option<Packet>> {
    Ok(state.store.run_packet(&run_id).await?)
}

/// Allows what a session waits for, this once, or says no. Its session goes on either way.
#[tauri::command]
pub async fn permission_answer(
    state: State<'_, AppState>,
    permission_id: String,
    allow: bool,
) -> AppResult<()> {
    let answer = if allow {
        Answer::Allowed
    } else {
        Answer::Denied
    };
    Ok(state
        .store
        .answer_permission(&permission_id, answer)
        .await?)
}

/// The question that waits, and the rules of the session that asks it.
async fn asked(state: &AppState, permission_id: &str) -> AppResult<(Permission, PathBuf, Rules)> {
    let gone = || AppError::new("not_found", "Nobody waits for this answer any more.");
    let open = state.store.open_permissions().await?;
    let ask = open
        .into_iter()
        .find(|a| a.id == permission_id)
        .ok_or_else(gone)?;
    let log = state
        .store
        .get_run(&ask.run_id)
        .await?
        .log_path
        .ok_or_else(gone)?;
    let path = rules_beside(Path::new(&log));
    let rules = Rules::load(&path).map_err(|e| gone().with_details(e.to_string()))?;
    Ok((ask, path, rules))
}

/// The rule that "Always allow" would keep for a question: the whole command, letter for letter. `None` when there is none,
/// for example for a chain of commands.
#[tauri::command]
pub async fn permission_rule(
    state: State<'_, AppState>,
    permission_id: String,
) -> AppResult<Option<String>> {
    let (ask, _, rules) = asked(&state, &permission_id).await?;
    Ok(rule_for(&ask.tool, &ask.what, &rules))
}

/// Keeps that rule for the project, and allows what was asked. The session that asks follows it too.
#[tauri::command]
pub async fn permission_always(state: State<'_, AppState>, permission_id: String) -> AppResult<()> {
    let (ask, path, mut rules) = asked(&state, &permission_id).await?;
    let Some(rule) = rule_for(&ask.tool, &ask.what, &rules) else {
        let why = "There is no rule for this. You can allow it once.";
        return Err(AppError::new("invalid", why));
    };
    let mut settings = state.store.get_project(&ask.project_id).await?.settings;
    if !settings.always_allowed.contains(&rule) {
        settings.always_allowed.push(rule.clone());
        state
            .store
            .update_project_settings(&ask.project_id, &settings)
            .await?;
    }
    rules.allowed.push(rule);
    if let Err(e) = rules.save(&path) {
        tracing::warn!(error = %e, "the session that asks does not know the new rule");
    }
    Ok(state
        .store
        .answer_permission(&permission_id, Answer::Allowed)
        .await?)
}

/// A task with what one needs to know about it outside its project.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct WorkItem {
    /// The task.
    pub task: Task,
    /// The name of its project.
    pub project: String,
    /// The newest run that worked on it, or one that prepares that. One that only looks at a session does not count.
    pub run: Option<Run>,
    /// The reviews of what `run` did, the oldest first.
    pub reviews: Vec<Run>,
    /// Whether it used far more than planned.
    pub over_estimate: bool,
    /// What the user said to it and no session has read yet, the oldest first.
    pub unread: Vec<TaskMessage>,
    /// Whether it was asked to pause and still finishes its step.
    pub pausing: bool,
    /// Whether it was cancelled and its session has not ended yet.
    pub cancelling: bool,
    /// How its session went in circles, when it waits for the user because of that.
    pub circles: Option<Circles>,
}

/// A project whose plan waits for approval.
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
pub struct WaitingPlan {
    /// The project.
    pub id: String,
    /// Its name.
    pub name: String,
    /// When the plan was written.
    pub since: i64,
}

/// What happens in a workspace.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct WorkNow {
    /// Tasks that are worked on or checked.
    pub running: Vec<WorkItem>,
    /// The tasks that the user paused.
    pub paused: Vec<WorkItem>,
    /// Tasks on which the user goes on by hand.
    pub with_you: Vec<WorkItem>,
    /// Projects whose plan waits for approval.
    pub plans: Vec<WaitingPlan>,
    /// Tasks that go on only when a person decides, the one that waits longest first.
    pub needs_you: Vec<WorkItem>,
    /// The latest tasks that became a commit, the newest first.
    pub commits: Vec<WorkItem>,
    /// The tasks whose work ended last, in whatever way, the newest first.
    pub ended: Vec<EndedTask>,
    /// What sessions want to do and wait to be allowed, the oldest first.
    pub asks: Vec<Permission>,
}

/// Most commits in [`WorkNow`].
const RECENT: i64 = 5;

/// What runs, waits for the user and was finished in the projects of a workspace.
#[tauri::command]
pub async fn work_now(state: State<'_, AppState>, workspace_id: String) -> AppResult<WorkNow> {
    use TaskStatus::{Blocked, Done, Failed, InProgress, NeedsHuman, Paused, Verifying, WithYou};
    let store = &state.store;
    store.get_workspace(&workspace_id).await?;
    let mut projects = store.list_projects(&workspace_id).await?;
    // Always in the same places on the screen.
    projects.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let to_approve = store.projects_to_approve().await?;
    let waiting = |p: &Project| {
        let since = *to_approve.get(&p.id)?;
        let (id, name) = (p.id.clone(), p.name.clone());
        Some(WaitingPlan { id, name, since })
    };
    let plans = projects.iter().filter_map(waiting).collect();
    let (mut running, mut paused) = (Vec::new(), Vec::new());
    let mut with_you = Vec::new();
    let (mut needs_you, mut commits) = (Vec::new(), Vec::new());
    let names: HashMap<&str, &str> = projects
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str()))
        .collect();
    for task in store.list_tasks_now(&workspace_id, RECENT).await? {
        let list = match task.status {
            InProgress | Verifying => &mut running,
            Paused => &mut paused,
            WithYou => &mut with_you,
            NeedsHuman | Failed | Blocked => &mut needs_you,
            Done if task.commit_sha.is_some() => &mut commits,
            _ => continue,
        };
        // A project that was added in this moment is there the next time.
        if let Some(name) = names.get(task.project_id.as_str()) {
            list.push(((*name).to_owned(), task));
        }
    }
    needs_you.sort_by_key(|(_, task)| task.updated_at);
    commits.sort_by_key(|(_, task)| std::cmp::Reverse(task.updated_at));
    let mut asks = store.open_permissions().await?;
    asks.retain(|a| a.workspace_id == workspace_id);
    Ok(WorkNow {
        asks,
        plans,
        running: with_runs(&state, running).await?,
        paused: with_runs(&state, paused).await?,
        with_you: with_runs(&state, with_you).await?,
        needs_you: with_runs(&state, needs_you).await?,
        commits: with_runs(&state, commits).await?,
        ended: ended_lately(&state, &workspace_id, &projects).await?,
    })
}

pub(super) async fn with_runs(
    state: &AppState,
    tasks: Vec<(String, Task)>,
) -> AppResult<Vec<WorkItem>> {
    let store = &state.store;
    let mut items = Vec::with_capacity(tasks.len());
    let mut used: HashMap<String, HashMap<String, i64>> = HashMap::new();
    for (project, task) in tasks {
        let mut runs = store.list_task_runs(&task.id).await?;
        // A look at a session goes on beside it, and is not what the user wants to see.
        runs.retain(|r| r.kind != RunKind::Watch);
        // Its log is read together with the one of the work, from the start of the work until the task ends.
        let is_review = |r: &Run| matches!(r.kind, RunKind::Verify | RunKind::Review);
        let work = runs.iter().position(|r| r.kind.is_work()).unwrap_or(0);
        // What prepares the next try is newer than the work. Nothing is prepared any more when the task ended.
        let goes_on = task.status.is_active() || task.status == TaskStatus::Paused;
        let newest = runs.iter().position(|r| goes_on && !is_review(r));
        let shown = newest.unwrap_or(work);
        let newer = runs.drain(..shown.min(runs.len()));
        let mut reviews: Vec<Run> = newer.filter(is_review).collect();
        reviews.reverse();
        let run = runs.into_iter().next();
        if !used.contains_key(&task.project_id) {
            let by_task = store.tokens_by_task(&task.project_id).await?;
            used.insert(task.project_id.clone(), by_task.into_iter().collect());
        }
        let own = used.get(&task.project_id).and_then(|u| u.get(&task.id));
        let mut unread = store.list_messages(&task.id).await?;
        unread.retain(|m| m.heard_at.is_none());
        items.push(WorkItem {
            circles: circles_of(store, &task).await?,
            unread,
            pausing: state.work.is_pausing(&task.id).await,
            cancelling: state.work.is_cancelling(&task.id).await,
            over_estimate: is_over_estimate(own.copied().unwrap_or(0), task.token_estimate),
            task,
            project,
            run,
            reviews,
        });
    }
    Ok(items)
}

/// Every task of a project, for its board.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct Board {
    /// The milestones of all its plans, in order.
    pub milestones: Vec<Milestone>,
    /// The tasks, by milestone and then by their place in it.
    pub tasks: Vec<Task>,
    /// The ids of those that used far more than planned.
    pub over_estimate: Vec<String>,
}

/// The project's board as it is now.
#[tauri::command]
pub async fn task_board(state: State<'_, AppState>, project_id: String) -> AppResult<Board> {
    state.store.get_project(&project_id).await?;
    let tasks = state.store.list_tasks(&project_id).await?;
    let mut over_estimate = Vec::new();
    for (id, tokens) in state.store.tokens_by_task(&project_id).await? {
        let task = tasks.iter().find(|t| t.id == id);
        if task.is_some_and(|t| is_over_estimate(tokens, t.token_estimate)) {
            over_estimate.push(id);
        }
    }
    Ok(Board {
        milestones: state.store.list_milestones(&project_id).await?,
        tasks,
        over_estimate,
    })
}

/// When each task of a project was really worked on, for its roadmap. Tasks that nobody started are left out.
#[tauri::command]
pub async fn task_times(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<TaskTimes>> {
    state.store.get_project(&project_id).await?;
    Ok(state.store.task_times(&project_id).await?)
}

/// The chain of unfinished tasks that decides how much is left in a project.
#[tauri::command]
pub async fn task_critical_path(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<CriticalPath> {
    let store = &state.store;
    store.get_project(&project_id).await?;
    let used = store.tokens_by_task(&project_id).await?;
    let used: HashMap<String, i64> = used.into_iter().collect();
    let left = |t: &Task| {
        let own = used.get(&t.id).copied().unwrap_or(0);
        t.token_estimate.saturating_sub(own).max(0)
    };
    let tasks = store.list_tasks(&project_id).await?;
    let milestones = store.list_milestones(&project_id).await?;
    Ok(critical_path(&tasks, &milestones, left))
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
