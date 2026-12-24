//! Budgets: what was used against each limit, what that means for the next run, and which cheaper
//! model takes over near a limit. The rules are pure; only [`standing`] reads the database.

mod chart;
mod check;
mod model;
mod overview;
mod period;
mod rules;
mod standing;

pub use chart::{DayUse, Series, UsageChart};
pub use check::{check_plan, PlanWarning};
pub use model::{cheaper, family};
pub use overview::{
    project_budget, tell_apart, today, workspace_budget, LimitRow, ProjectBudget, TaskUse,
    TodayUse, WorkspaceBudget,
};
pub use period::{moment, Period};
pub use rules::{is_over_estimate, level, percent, Level};
pub use standing::{standing, workspace_standing, Blocked, LimitUse, Standing};
