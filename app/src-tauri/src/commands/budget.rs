//! `budget_*` commands: what was used, the limits, and what happens near them.

use jiff::ZonedDateTime;
use lodestone_budget::{
    check_plan, LimitRow, PlanWarning, ProjectBudget, TodayUse, WorkspaceBudget,
};
use lodestone_domain::{BudgetRules, BudgetScope};
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

/// What was used today on this computer, against the daily limit.
#[tauri::command]
pub async fn budget_today(state: State<'_, AppState>) -> AppResult<TodayUse> {
    Ok(lodestone_budget::today(&state.store, &ZonedDateTime::now()).await?)
}

/// What a workspace used, and its limits.
#[tauri::command]
pub async fn budget_workspace(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<WorkspaceBudget> {
    let now = ZonedDateTime::now();
    Ok(lodestone_budget::workspace_budget(&state.store, &workspace_id, &now).await?)
}

/// What a project used, and the limits that apply to it.
#[tauri::command]
pub async fn budget_project(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<ProjectBudget> {
    Ok(lodestone_budget::project_budget(&state.store, &project_id, &ZonedDateTime::now()).await?)
}

/// Whether a plan fits in the limits.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct PlanCheck {
    /// What the project's open tasks still need. The warnings count it.
    pub planned: i64,
    /// The limits that apply to the project.
    pub limits: Vec<LimitRow>,
    /// Those that the plan would come too close to.
    pub warnings: Vec<PlanWarning>,
    /// What happens near a limit.
    pub rules: BudgetRules,
}

/// Compares what each task of a plan is expected to use with the project's limits.
#[tauri::command]
pub async fn budget_check(
    state: State<'_, AppState>,
    project_id: String,
    estimates: Vec<i64>,
) -> AppResult<PlanCheck> {
    let budget =
        lodestone_budget::project_budget(&state.store, &project_id, &ZonedDateTime::now()).await?;
    Ok(PlanCheck {
        warnings: check_plan(&budget.limits, budget.planned, &estimates, &budget.rules),
        limits: budget.limits,
        planned: budget.planned,
        rules: budget.rules,
    })
}

/// Sets a limit in tokens, or takes it away without `tokens`.
#[tauri::command]
pub async fn budget_set_limit(
    state: State<'_, AppState>,
    scope: BudgetScope,
    scope_id: Option<String>,
    tokens: Option<i64>,
) -> AppResult<()> {
    let set = state.store.set_limit(scope, scope_id.as_deref(), tokens);
    Ok(set.await?)
}

/// Changes what happens near a limit.
#[tauri::command]
pub async fn budget_set_rules(state: State<'_, AppState>, rules: BudgetRules) -> AppResult<()> {
    Ok(state.store.set_budget_rules(&rules).await?)
}
