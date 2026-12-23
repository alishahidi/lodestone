//! What the Budget screens show.

use chrono::{DateTime, Local};
use lodestone_domain::{BudgetRules, BudgetScope, Project, Task};
use lodestone_store::{Store, StoreResult};
use serde::Serialize;

use crate::chart::{by_model, by_project, UsageChart};
use crate::period::Period;
use crate::rules::is_over_estimate;
use crate::standing::LimitUse;

/// How many days the charts show.
const DAYS: u64 = 14;
/// How many tasks are listed as the most expensive ones.
const EXPENSIVE: usize = 4;

/// What was used today on this computer, against the daily limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TodayUse {
    /// Tokens used.
    pub used: i64,
    /// The daily limit, if one is set.
    pub limit: Option<LimitUse>,
    /// What happens near it.
    pub rules: BudgetRules,
}

/// One place that can have a limit, with what it used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LimitRow {
    /// What the limit is for.
    pub scope: BudgetScope,
    /// The workspace, or the project, also for a task. The day has none.
    pub scope_id: Option<String>,
    /// The name of the project, or the key of the task.
    pub name: Option<String>,
    /// Tokens used.
    pub used: i64,
    /// The limit, if one is set.
    pub limit: Option<LimitUse>,
}

/// What a workspace used, and its limits.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceBudget {
    /// Tokens the workspace used today.
    pub today: i64,
    /// What they cost, as Claude Code reports it.
    pub cost_today: f64,
    /// Tokens it read from the cache today.
    pub cache_reads: i64,
    /// How many of today's tokens stand for them.
    pub cache_counted: i64,
    /// The day, the workspace, each project, and the unfinished task that is closest to its limit.
    pub limits: Vec<LimitRow>,
    /// The last days by model.
    pub by_model: UsageChart,
    /// The last days by project.
    pub by_project: UsageChart,
    /// What happens near a limit.
    pub rules: BudgetRules,
}

/// What a task used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TaskUse {
    /// The task.
    pub id: String,
    /// Its key, such as `BIL-32`.
    pub key: String,
    /// What it is about.
    pub title: String,
    /// Tokens of all its runs.
    pub tokens: i64,
    /// Whether that is far more than planned.
    pub over_estimate: bool,
}

/// What a project used, and the limits that apply to it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectBudget {
    /// What its open tasks still need, by their estimates.
    pub planned: i64,
    /// The day, the workspace, the project, and its unfinished task that used the most.
    pub limits: Vec<LimitRow>,
    /// The last days by model.
    pub by_model: UsageChart,
    /// The tasks that used the most.
    pub expensive: Vec<TaskUse>,
    /// What happens near a limit.
    pub rules: BudgetRules,
}

/// The limits that are set, and the rules for them.
struct Limits {
    budgets: Vec<lodestone_domain::Budget>,
    rules: BudgetRules,
}

impl Limits {
    async fn read(store: &Store) -> StoreResult<Self> {
        Ok(Self {
            budgets: store.list_budgets().await?,
            rules: store.budget_rules().await?,
        })
    }

    fn of(&self, scope: BudgetScope, id: Option<&str>, used: i64) -> Option<LimitUse> {
        let mut all = self.budgets.iter();
        let found = all.find(|b| b.scope == scope && b.scope_id.as_deref() == id)?;
        Some(LimitUse::new(scope, used, found.limit_tokens, &self.rules))
    }

    fn row(
        &self,
        scope: BudgetScope,
        id: Option<&str>,
        name: Option<String>,
        used: i64,
    ) -> LimitRow {
        LimitRow {
            scope,
            scope_id: id.map(Into::into),
            name,
            used,
            limit: self.of(scope, id, used),
        }
    }
}

/// Reads what was used today on this computer.
pub async fn today(store: &Store, now: &DateTime<Local>) -> StoreResult<TodayUse> {
    let limits = Limits::read(store).await?;
    let used = store.used_since(Period::at(now).day).await?;
    Ok(TodayUse {
        used,
        limit: limits.of(BudgetScope::Daily, None, used),
        rules: limits.rules,
    })
}

/// The unfinished task of a project that used the most, if its tasks have a limit.
async fn largest_task(
    store: &Store,
    limits: &Limits,
    project_id: &str,
) -> StoreResult<Option<LimitRow>> {
    let scope = BudgetScope::Task;
    if limits.of(scope, Some(project_id), 0).is_none() {
        return Ok(None);
    }
    let tasks = store.list_tasks(project_id).await?;
    let used = store.tokens_by_task(project_id).await?;
    let open = used.into_iter().find_map(|(id, tokens)| {
        let task = tasks.iter().find(|t| t.id == id)?;
        (!task.status.is_terminal()).then(|| (task.key.clone(), tokens))
    });
    Ok(open.map(|(key, tokens)| limits.row(scope, Some(project_id), Some(key), tokens)))
}

/// Names can repeat, only folders cannot. Then the prefix of the tasks says which one is meant.
pub fn tell_apart(projects: &mut [Project]) {
    let names: Vec<_> = projects.iter().map(|p| p.name.clone()).collect();
    for project in projects {
        if names.iter().filter(|n| **n == project.name).count() > 1 {
            project.name = format!("{} ({})", project.name, project.key_prefix);
        }
    }
}

/// Reads what a workspace used, and its limits.
pub async fn workspace_budget(
    store: &Store,
    workspace_id: &str,
    now: &DateTime<Local>,
) -> StoreResult<WorkspaceBudget> {
    store.get_workspace(workspace_id).await?;
    let limits = Limits::read(store).await?;
    let period = Period::at(now);
    let days = Period::days(now, DAYS);
    let since = days.first().map_or(period.month, |d| period.month.min(*d));
    let runs = store.spent_runs(workspace_id, since).await?;
    // By name: the store has the latest first, and rows and colours should not move with every run.
    let mut projects = store.list_projects(workspace_id).await?;
    projects.sort_by_cached_key(|p| (p.name.to_lowercase(), p.id.clone()));
    tell_apart(&mut projects);

    let this_month = |project: Option<&str>| -> i64 {
        let of = |id: &Option<String>| project.is_none() || id.as_deref() == project;
        let own = runs
            .iter()
            .filter(|r| r.at >= period.month && of(&r.project_id));
        own.map(|r| r.tokens).sum()
    };
    let everywhere = store.used_since(period.day).await?;
    let mut rows = vec![
        limits.row(BudgetScope::Daily, None, None, everywhere),
        limits.row(
            BudgetScope::Workspace,
            Some(workspace_id),
            None,
            this_month(None),
        ),
    ];
    let mut largest: Option<LimitRow> = None;
    for p in &projects {
        let (id, name) = (Some(p.id.as_str()), Some(p.name.clone()));
        rows.push(limits.row(BudgetScope::Project, id, name, this_month(id)));
        let task = largest_task(store, &limits, &p.id).await?;
        let share = |row: &Option<LimitRow>| {
            let limit = row.as_ref().and_then(|r| r.limit.as_ref());
            limit.map(|l| l.percent)
        };
        if share(&task) > share(&largest) {
            largest = task;
        }
    }
    rows.extend(largest);

    let today = || runs.iter().filter(|r| r.at >= period.day);
    let names: Vec<_> = projects.into_iter().map(|p| (p.id, p.name)).collect();
    Ok(WorkspaceBudget {
        today: today().map(|r| r.tokens).sum(),
        cost_today: today().map(|r| r.cost_usd).sum(),
        cache_reads: today().map(|r| r.cache_read_tokens).sum(),
        cache_counted: today().map(|r| r.cache_read_counted).sum(),
        limits: rows,
        by_model: by_model(&runs, &days),
        by_project: by_project(&runs, &days, &names),
        rules: limits.rules,
    })
}

/// Reads what a project used, and the limits that apply to it.
pub async fn project_budget(
    store: &Store,
    project_id: &str,
    now: &DateTime<Local>,
) -> StoreResult<ProjectBudget> {
    let workspace_id = store.get_project(project_id).await?.workspace_id;
    let limits = Limits::read(store).await?;
    let period = Period::at(now);
    let days = Period::days(now, DAYS);
    let used = store
        .used(project_id, None, period.day, period.month)
        .await?;
    let since = days.first().copied().unwrap_or(period.day);
    let mut runs = store.spent_runs(&workspace_id, since).await?;
    runs.retain(|r| r.project_id.as_deref() == Some(project_id));

    let tasks = store.list_tasks(project_id).await?;
    let by_task = store.tokens_by_task(project_id).await?;
    // The one that used the most is the first.
    let mut spent = Vec::new();
    for (id, tokens) in by_task {
        spent.extend(tasks.iter().find(|t| t.id == id).map(|t| (t, tokens)));
    }
    let left = |task: &Task| {
        let used = spent.iter().find(|(t, _)| t.id == task.id);
        let used = used.map_or(0, |(_, tokens)| *tokens);
        task.token_estimate.saturating_sub(used).max(0)
    };
    let open = tasks.iter().filter(|t| !t.status.is_terminal());
    let planned = open.map(left).fold(0_i64, i64::saturating_add);
    let largest = spent.iter().find(|(t, _)| !t.status.is_terminal());
    let (key, largest) = largest.map_or((None, 0), |(t, n)| (Some(t.key.clone()), *n));
    let id = Some(project_id);
    let expensive = spent.iter().take(EXPENSIVE).map(|(task, tokens)| TaskUse {
        id: task.id.clone(),
        key: task.key.clone(),
        title: task.title.clone(),
        tokens: *tokens,
        over_estimate: is_over_estimate(*tokens, task.token_estimate),
    });
    Ok(ProjectBudget {
        planned,
        limits: vec![
            limits.row(BudgetScope::Daily, None, None, used.today),
            limits.row(
                BudgetScope::Workspace,
                Some(&workspace_id),
                None,
                used.workspace,
            ),
            limits.row(BudgetScope::Project, id, None, used.project),
            limits.row(BudgetScope::Task, id, key, largest),
        ],
        by_model: by_model(&runs, &days),
        expensive: expensive.collect(),
        rules: limits.rules,
    })
}
