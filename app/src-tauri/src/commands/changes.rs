//! `change_*` commands: one request for several projects of a workspace, its plan, and the user's yes to it.

use jiff::ZonedDateTime;
use lodestone_budget::check_plan;
use lodestone_domain::changes::together::{Together, TogetherOutcome};
use lodestone_domain::{
    BudgetScope, ChangeSet, ChangeSetState, Id, PartPlan, Permission, ReviewedWork, RunKind, Task,
};
use lodestone_git::Git;
use lodestone_orchestrator::commands::COMMAND_LIMIT;
use lodestone_orchestrator::schedule::WorkEvent;
use lodestone_planner::run::Planner;
use lodestone_runner::ClaudeRunner;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use super::branches::{note, prepare_all, undo_all};
use super::budget::PlanCheck;
use super::plan::{follow, Progress};
use super::task::{announce, check_together_after, task_loop, with_runs, WorkItem, STOP_LIMIT};
use crate::active_runs::{Job, RunTicket};
use crate::error::{AppError, AppResult};
use crate::events::ChangeProgressEvent;
use crate::state::AppState;

/// The id of its planning in [`crate::active_runs::ActiveRuns`]: a change set is planned once at a time.
fn planning_id(change_id: &str) -> String {
    format!("change-{change_id}")
}

/// Keeps everybody else away from a change set, until the ticket is dropped.
fn reserve(state: &AppState, change_id: &str) -> AppResult<RunTicket> {
    let ticket = state.runs.reserve(&planning_id(change_id));
    ticket.ok_or_else(being_planned)
}

fn being_planned() -> AppError {
    AppError::new("busy", "Claude Code is planning this now.")
}

/// A change set, and whether Claude Code plans it now.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ChangeEntry {
    /// The change set.
    pub change: ChangeSet,
    /// Whether it is being planned.
    pub planning: bool,
}

impl ChangeEntry {
    fn new(state: &AppState, change: ChangeSet) -> Self {
        let planning = state.runs.is_active(&planning_id(&change.id));
        Self { change, planning }
    }
}

/// The change sets of a workspace, newest first.
#[tauri::command]
pub async fn change_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<ChangeEntry>> {
    let all = state.store.list_change_sets(&workspace_id).await?;
    let entries = all.into_iter().map(|c| ChangeEntry::new(&state, c));
    Ok(entries.collect())
}

/// One change set.
#[tauri::command]
pub async fn change_get(state: State<'_, AppState>, change_id: String) -> AppResult<ChangeEntry> {
    let change = state.store.get_change_set(&change_id).await?;
    Ok(ChangeEntry::new(&state, change))
}

/// Keeps a request for several projects. Nobody plans it yet.
#[tauri::command]
pub async fn change_create(
    state: State<'_, AppState>,
    workspace_id: String,
    request: String,
    project_ids: Vec<String>,
) -> AppResult<ChangeSet> {
    let new = state
        .store
        .create_change_set(&workspace_id, &request, &project_ids);
    let new = new.await?;
    state.store.attach_to_change(&workspace_id, &new.id).await?;
    Ok(new)
}

/// Changes the request or the projects. A plan for the old words goes. The code is `busy` while it is planned.
#[tauri::command]
pub async fn change_describe(
    state: State<'_, AppState>,
    change_id: String,
    request: String,
    project_ids: Vec<String>,
) -> AppResult<ChangeSet> {
    let _ticket = reserve(&state, &change_id)?;
    let new = state
        .store
        .describe_change_set(&change_id, &request, &project_ids);
    Ok(new.await?)
}

/// Lets Claude Code plan a change set, and keeps the plan. How it goes is sent as `change:progress`. The code is `busy`
/// when it is being planned already.
#[tauri::command]
pub async fn change_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    change_id: String,
) -> AppResult<ChangeSet> {
    let on_progress = tell_progress(app, &change_id);
    plan_change(&state, &change_id, on_progress).await
}

/// Lets Claude Code change the plan of a change set as the user says in `wish`. Everything else as in [`change_plan`].
#[tauri::command]
pub async fn change_revise(
    app: AppHandle,
    state: State<'_, AppState>,
    change_id: String,
    wish: String,
) -> AppResult<ChangeSet> {
    let on_progress = tell_progress(app, &change_id);
    revise_change(&state, &change_id, &wish, on_progress).await
}

/// Changes the part of one project in a plan by hand. `version` is the one that the user began with. The code is `busy`
/// while it is planned.
#[tauri::command]
pub async fn change_edit_part(
    state: State<'_, AppState>,
    change_id: String,
    version: i64,
    project_id: String,
    plan: PartPlan,
) -> AppResult<ChangeSet> {
    let _ticket = reserve(&state, &change_id)?;
    let edited = state
        .store
        .edit_change_part(&change_id, version, &project_id, &plan);
    Ok(edited.await?)
}

/// Sends how the planning goes as `change:progress`.
fn tell_progress(app: AppHandle, change_id: &str) -> impl FnMut(Progress) + Send {
    let id = change_id.to_owned();
    move |progress: Progress| {
        let Progress {
            run_id,
            attempt,
            activity,
        } = progress;
        let event = ChangeProgressEvent {
            change_id: id.clone(),
            run_id,
            attempt,
            activity,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit change:progress");
        }
    }
}

/// [`change_plan`] without the window. `on_progress` hears how it goes.
pub async fn plan_change(
    state: &AppState,
    change_id: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<ChangeSet> {
    let (ticket, planner) = planning(state, change_id).await?;
    let planned = planner.plan_change_set(change_id, follow(&ticket, on_progress));
    Ok(planned.await?)
}

/// [`change_revise`] without the window.
pub async fn revise_change(
    state: &AppState,
    change_id: &str,
    wish: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<ChangeSet> {
    let (ticket, planner) = planning(state, change_id).await?;
    let planned = planner.revise_change_set(change_id, wish, follow(&ticket, on_progress));
    Ok(planned.await?)
}

/// Who plans a change set, and the ticket that keeps everybody else away meanwhile.
async fn planning(
    state: &AppState,
    change_id: &str,
) -> AppResult<(RunTicket, Planner<ClaudeRunner>)> {
    let job = Job::PlanningTogether;
    let ticket = state.runs.reserve_for(&planning_id(change_id), job);
    let ticket = ticket.ok_or_else(being_planned)?;
    let claude = state.claude_path().await;
    let runner = ClaudeRunner::new(claude.ok_or_else(AppError::claude_missing)?);
    let planner = Planner::new(runner, state.store.clone(), state.data_dir());
    Ok((ticket, planner))
}

/// Stops the planning of a change set. Does nothing when nobody plans it.
#[tauri::command]
pub async fn change_cancel(state: State<'_, AppState>, change_id: String) -> AppResult<()> {
    state.runs.cancel(&planning_id(&change_id));
    Ok(())
}

/// Stops the planning of a change set and waits until it has ended: what it used is recorded with the workspace.
async fn end_plan(state: &AppState, change_id: &str) -> AppResult<()> {
    let id = planning_id(change_id);
    state.runs.cancel(&id);
    match state.runs.wait(&id, STOP_LIMIT).await {
        true => Ok(()),
        false => Err(AppError::new(
            "busy",
            "Claude Code does not stop planning. Try again in a moment.",
        )),
    }
}

/// Stops the planning of every change set of a workspace, or only of those with this project.
pub(super) async fn end_change_plans(
    state: &AppState,
    workspace_id: &str,
    project_id: Option<&str>,
) -> AppResult<()> {
    for change in state.store.list_change_sets(workspace_id).await? {
        let has = |id: &str| change.parts.iter().any(|p| p.project_id == id);
        if project_id.is_none_or(has) {
            end_plan(state, &change.id).await?;
        }
    }
    Ok(())
}

/// Deletes a change set that is not approved.
#[tauri::command]
pub async fn change_delete(state: State<'_, AppState>, change_id: String) -> AppResult<()> {
    end_plan(&state, &change_id).await?;
    Ok(state.store.delete_change_set(&change_id).await?)
}

/// Approves a change set, so that every project that changes has its task. `version` is the one that the user saw.
/// Nothing is started: see [`change_start`]. The work is for `branch` in each of them, which is checked out then and made where
/// it is not there. Without one it is for what is checked out when the work begins.
#[tauri::command]
pub async fn change_approve(
    state: State<'_, AppState>,
    change_id: String,
    version: i64,
    branch: Option<String>,
) -> AppResult<ChangeSet> {
    let _ticket = reserve(&state, &change_id)?;
    let store = &state.store;
    let Some(branch) = branch else {
        return Ok(store.approve_change_set(&change_id, version).await?);
    };
    let mut projects = Vec::new();
    for part in store.get_change_set(&change_id).await?.parts {
        if part.plan.is_some() {
            projects.push(store.get_project(&part.project_id).await?);
        }
    }
    let places = prepare_all(&state, projects, &branch, false).await?;
    let change = match store.approve_change_set(&change_id, version).await {
        Ok(change) => change,
        Err(e) => {
            undo_all(&state, places).await;
            return Err(e.into());
        }
    };
    for linked in change.parts.iter().filter_map(|p| p.task.as_ref()) {
        if let Some(plan) = store.get_task(&linked.id).await?.milestone_id {
            store.move_plan(&plan, branch.trim()).await?;
        }
    }
    for (project, place) in &places {
        note(&state, &project.id, place.as_ref()).await?;
    }
    Ok(change)
}

/// Starts the tasks of an approved change set in all its projects, or goes on with them. A project that waits for another
/// one goes on when that is done. How it goes is sent as `task:progress` and `work:changed`.
#[tauri::command]
pub async fn change_start(
    app: AppHandle,
    state: State<'_, AppState>,
    change_id: String,
) -> AppResult<()> {
    let tell = |project_id: &str| announce(app.clone(), project_id.to_owned());
    start_change(&state, &change_id, tell).await
}

/// [`change_start`] without the window. `on_event` makes what hears how it goes in one project.
pub async fn start_change<E: Fn(WorkEvent) + Send + Sync + 'static>(
    state: &AppState,
    change_id: &str,
    on_event: impl Fn(&str) -> E,
) -> AppResult<()> {
    let tasks = task_loop(state).await?;
    Ok(state.work.start_change(&tasks, change_id, on_event).await?)
}

/// The work on the tasks of a change set.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct ChangeWork {
    /// Its tasks, in the order they run. One that was deleted is left out.
    pub items: Vec<WorkItem>,
    /// What their sessions want to do and wait to be allowed, the oldest first.
    pub asks: Vec<Permission>,
    /// The branch that their work is for, when it is the same everywhere.
    pub branch: Option<String>,
    /// What came of checking the projects together, as they are now. `None` when that was not done yet.
    pub together: Option<Together>,
    /// How that ended.
    pub outcome: Option<TogetherOutcome>,
    /// Whether they are checked together now.
    pub checking: bool,
}

/// How the work on each task of a change set goes.
#[tauri::command]
pub async fn change_work(state: State<'_, AppState>, change_id: String) -> AppResult<ChangeWork> {
    let store = &state.store;
    let change = store.get_change_set(&change_id).await?;
    let mut tasks = Vec::new();
    for linked in change.parts.iter().filter_map(|p| p.task.as_ref()) {
        let project = store.get_project(&linked.project_id).await?;
        // The user can have switched in a terminal since. A folder that cannot be read hides no work.
        if let Err(e) = state.work.follow_folder(&project.id, None).await {
            tracing::debug!(error = %e, "the work did not follow the folder");
        }
        tasks.push((project.name, store.get_task(&linked.id).await?));
    }
    let mut asks = store.open_permissions().await?;
    asks.retain(|a| tasks.iter().any(|(_, t)| t.id == a.task_id));
    let mut branches = Vec::new();
    for (_, task) in &tasks {
        branches.push(store.branch_for_task(task).await?);
    }
    branches.dedup();
    let branch = match branches.as_slice() {
        [one] if !one.is_empty() => Some(one.clone()),
        _ => None,
    };
    let together = state.work.last_together(&Git, &change_id).await?;
    Ok(ChangeWork {
        items: with_runs(&state, tasks).await?,
        asks,
        branch,
        outcome: together.as_ref().map(Together::outcome),
        together,
        checking: state.work.checks_together(&change_id).await,
    })
}

/// Checks the projects of a change set together, once more when that was done before. Its answer comes when it is done.
#[tauri::command]
pub async fn change_check_together(
    state: State<'_, AppState>,
    change_id: String,
) -> AppResult<Together> {
    let (work, data_dir) = (&state.work, state.data_dir());
    let made = work.check_together(&Git, data_dir, &change_id, COMMAND_LIMIT, || {});
    Ok(made.await?)
}

/// Notes that the user approves the work of these projects: the commits that they looked at. Nothing is merged.
#[tauri::command]
pub async fn change_approve_work(
    state: State<'_, AppState>,
    change_id: String,
    works: Vec<ReviewedWork>,
) -> AppResult<ChangeSet> {
    Ok(state.store.approve_work(&change_id, &works).await?)
}

/// Takes the work of one project out of its folder again. It is kept. What is left is checked together again.
#[tauri::command]
pub async fn change_roll_back(
    app: AppHandle,
    state: State<'_, AppState>,
    change_id: String,
    work: ReviewedWork,
) -> AppResult<ChangeSet> {
    let task = roll_back(&state, &change_id, &work).await?;
    check_together_after(app, &state, &task);
    Ok(state.store.get_change_set(&change_id).await?)
}

/// [`change_roll_back`] without the window and without the check after it.
pub async fn roll_back(state: &AppState, change_id: &str, work: &ReviewedWork) -> AppResult<Task> {
    state.work.follow_folder(&work.project_id, None).await?;
    Ok(state.work.roll_back(&Git, change_id, work).await?)
}

/// Brings back the work of a project that was rolled back. All is checked together again.
#[tauri::command]
pub async fn change_bring_back(
    app: AppHandle,
    state: State<'_, AppState>,
    change_id: String,
    project_id: String,
) -> AppResult<ChangeSet> {
    let task = state.work.bring_back(&Git, &change_id, &project_id).await?;
    check_together_after(app, &state, &task);
    Ok(state.store.get_change_set(&change_id).await?)
}

/// How the part of one project fits in the limits of that project.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct PartCheck {
    /// The project.
    pub project_id: Id,
    /// The model that works on it.
    pub model: String,
    /// The limits of the project and of one task in it.
    pub check: PlanCheck,
}

/// Whether a planned change set fits in the limits.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ChangeCheck {
    /// What all its parts are expected to use.
    pub estimate: i64,
    /// The limits that all its projects share.
    pub shared: PlanCheck,
    /// Each project that changes.
    pub parts: Vec<PartCheck>,
}

/// Compares what the parts of a change set are expected to use with the limits. Nothing when no project changes, or when
/// it is approved: its tasks are counted like all others then.
#[tauri::command]
pub async fn change_check(
    state: State<'_, AppState>,
    change_id: String,
) -> AppResult<Option<ChangeCheck>> {
    let change = state.store.get_change_set(&change_id).await?;
    if change.state != ChangeSetState::Planned {
        return Ok(None);
    }
    let now = ZonedDateTime::now();
    let is_own = |scope: BudgetScope| matches!(scope, BudgetScope::Project | BudgetScope::Task);
    let (mut shared, mut parts, mut estimates) = (None, vec![], vec![]);
    let mut planned = 0_i64;
    for part in &change.parts {
        let Some(plan) = &part.plan else { continue };
        let project = state.store.get_project(&part.project_id).await?;
        let budget = lodestone_budget::project_budget(&state.store, &project.id, &now).await?;
        let (own, all): (Vec<_>, Vec<_>) = budget.limits.into_iter().partition(|l| is_own(l.scope));
        let estimate = [plan.token_estimate];
        parts.push(PartCheck {
            project_id: project.id,
            model: project.settings.model_for(RunKind::Execute),
            check: PlanCheck {
                warnings: check_plan(&own, budget.planned, &estimate, &budget.rules),
                planned: budget.planned,
                limits: own,
                rules: budget.rules,
            },
        });
        estimates.extend(estimate);
        planned = planned.saturating_add(budget.planned);
        shared = Some((all, budget.rules));
    }
    let check = shared.map(|(limits, rules)| ChangeCheck {
        estimate: estimates.iter().fold(0, |a, b| a.saturating_add(*b)),
        shared: PlanCheck {
            warnings: check_plan(&limits, planned, &estimates, &rules),
            planned,
            limits,
            rules,
        },
        parts,
    });
    Ok(check)
}
