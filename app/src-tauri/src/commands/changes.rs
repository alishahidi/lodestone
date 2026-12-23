//! `change_*` commands: one request for several projects of a workspace, its plan, and the user's yes to it.

use chrono::Local;
use lodestone_budget::check_plan;
use lodestone_domain::{BudgetScope, ChangeSet, ChangeSetState, Id, RunKind};
use lodestone_planner::run::Planner;
use lodestone_runner::ClaudeRunner;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use super::budget::PlanCheck;
use super::plan::{follow, Progress};
use super::task::STOP_LIMIT;
use crate::active_runs::RunTicket;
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
    ticket.ok_or_else(|| AppError::new("busy", "Claude Code is planning this now."))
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
    Ok(new.await?)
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
    let id = change_id.clone();
    let on_progress = move |Progress { attempt, activity }| {
        let event = ChangeProgressEvent {
            change_id: id.clone(),
            attempt,
            activity,
        };
        if let Err(e) = event.emit(&app) {
            tracing::warn!(error = %e, "failed to emit change:progress");
        }
    };
    plan_change(&state, &change_id, on_progress).await
}

/// [`change_plan`] without the window. `on_progress` hears how it goes.
pub async fn plan_change(
    state: &AppState,
    change_id: &str,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<ChangeSet> {
    let ticket = reserve(state, change_id)?;
    let claude = state.claude_path().await;
    let runner = ClaudeRunner::new(claude.ok_or_else(AppError::claude_missing)?);
    let planner = Planner::new(runner, state.store.clone(), state.data_dir());
    let planned = planner.plan_change_set(change_id, follow(&ticket, on_progress));
    Ok(planned.await?)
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
/// Nothing is started.
#[tauri::command]
pub async fn change_approve(
    state: State<'_, AppState>,
    change_id: String,
    version: i64,
) -> AppResult<ChangeSet> {
    let _ticket = reserve(&state, &change_id)?;
    Ok(state.store.approve_change_set(&change_id, version).await?)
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
    let now = Local::now();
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
