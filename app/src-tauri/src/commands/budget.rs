//! `budget_*` commands: what was used, the limits, and what happens near them.

use chrono::Local;
use lodestone_budget::{TodayUse, WorkspaceBudget};
use lodestone_domain::{BudgetRules, BudgetScope};
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

/// What was used today on this computer, against the daily limit.
#[tauri::command]
pub async fn budget_today(state: State<'_, AppState>) -> AppResult<TodayUse> {
    Ok(lodestone_budget::today(&state.store, &Local::now()).await?)
}

/// What a workspace used, and its limits.
#[tauri::command]
pub async fn budget_workspace(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<WorkspaceBudget> {
    let now = Local::now();
    Ok(lodestone_budget::workspace_budget(&state.store, &workspace_id, &now).await?)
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
