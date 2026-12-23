//! Where a project stands against every limit that applies to it.

use lodestone_domain::{Budget, BudgetRules, BudgetScope, RunKind};
use lodestone_store::{Store, StoreResult};
use serde::Serialize;

use crate::model::cheaper;
use crate::period::Period;
use crate::rules::{level, percent, Level};

/// A limit, and how much of it is used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LimitUse {
    /// What the limit is for.
    pub scope: BudgetScope,
    /// Tokens used.
    pub used: i64,
    /// The limit in tokens.
    pub limit: i64,
    /// How much of it is used, in whole percent, rounded down. It can be more than 100.
    pub percent: i64,
    /// What that means.
    pub level: Level,
}

impl LimitUse {
    /// `used` tokens of `limit`, under these rules.
    pub fn new(scope: BudgetScope, used: i64, limit: i64, rules: &BudgetRules) -> Self {
        Self {
            scope,
            used,
            limit,
            percent: percent(used, limit),
            level: level(used, limit, rules),
        }
    }

    /// Says how much is used and what the user can do, for people.
    fn reason(&self) -> String {
        let (whose, then) = match self.scope {
            BudgetScope::Daily => ("today's budget", "or go on tomorrow"),
            BudgetScope::Workspace => (
                "this month's budget of the workspace",
                "or go on next month",
            ),
            BudgetScope::Project => ("this month's budget of the project", "or go on next month"),
            BudgetScope::Task => ("the budget for one task", "then try the task again"),
        };
        let (used, limit) = (short(self.used), short(self.limit));
        let percent = self.percent;
        format!("{percent}% of {whose} is used, {used} of {limit} tokens. Raise the limit, {then}.")
    }
}

/// 950, 5.9k, 182k or 1.24M: as in the user interface, but never rounded up to what is not reached.
fn short(tokens: i64) -> String {
    match tokens {
        ..1_000 => tokens.to_string(),
        1_000..1_000_000 => {
            let tenths = tokens / 100;
            let part = if tenths % 10 == 0 {
                String::new()
            } else {
                format!(".{}", tenths % 10)
            };
            format!("{}{part}k", tenths / 10)
        }
        _ => {
            let hundredths = tokens / 10_000;
            format!("{}.{:02}M", hundredths / 100, hundredths % 100)
        }
    }
}

/// A limit does not let a run start or go on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{reason}")]
pub struct Blocked {
    /// The limit's scope. One for a task says nothing about the other tasks.
    pub scope: BudgetScope,
    /// Why, for people.
    pub reason: String,
}

/// Every limit that applies, with its use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// The limits that are set: the day, the workspace, the project, and the task.
    pub limits: Vec<LimitUse>,
    /// What happens near them.
    pub rules: BudgetRules,
}

impl Standing {
    /// The limit that is used the most. It decides.
    pub fn strictest(&self) -> Option<&LimitUse> {
        self.limits.iter().max_by_key(|l| (l.level, l.percent))
    }

    /// Why nothing goes on from `from`, if so.
    fn blocked(&self, from: Level) -> Option<Blocked> {
        let limit = self.strictest().filter(|l| l.level >= from)?;
        Some(Blocked {
            scope: limit.scope,
            reason: limit.reason(),
        })
    }

    /// Whether something new may start.
    pub fn may_start(&self) -> Result<(), Blocked> {
        self.blocked(Level::Pause).map_or(Ok(()), Err)
    }

    /// Whether what runs may go on.
    pub fn may_go_on(&self) -> Result<(), Blocked> {
        self.blocked(Level::Stop).map_or(Ok(()), Err)
    }

    /// Whether a run may start, and the cheaper model it gets near a limit.
    pub fn for_run(&self, kind: RunKind, model: &str) -> Result<Option<&'static str>, Blocked> {
        // The review ends work that is paid for already, so it is not new.
        if matches!(kind, RunKind::Verify | RunKind::Review) {
            self.may_go_on()?;
        } else {
            self.may_start()?;
        }
        let is_near = self.strictest().is_some_and(|l| l.level >= Level::Warn);
        Ok(cheaper(model).filter(|_| is_near && self.rules.step_down))
    }
}

/// Reads where a project stands now, and one of its tasks.
pub async fn standing(
    store: &Store,
    project_id: &str,
    task_id: Option<&str>,
    period: Period,
) -> StoreResult<Standing> {
    let rules = store.budget_rules().await?;
    let budgets = store.list_budgets().await?;
    if budgets.is_empty() {
        return Ok(Standing {
            limits: Vec::new(),
            rules,
        });
    }
    let workspace_id = store.get_project(project_id).await?.workspace_id;
    let used = store
        .used(project_id, task_id, period.day, period.month)
        .await?;
    let one = |budget: &Budget| {
        let id = budget.scope_id.as_deref();
        let used = match budget.scope {
            BudgetScope::Daily => used.today,
            BudgetScope::Workspace if id == Some(&workspace_id) => used.workspace,
            BudgetScope::Project if id == Some(project_id) => used.project,
            BudgetScope::Task if id == Some(project_id) && task_id.is_some() => used.task,
            _ => return None,
        };
        let limit = budget.limit_tokens;
        Some(LimitUse::new(budget.scope, used, limit, &rules))
    };
    Ok(Standing {
        limits: budgets.iter().filter_map(one).collect(),
        rules,
    })
}

/// Reads where a workspace stands now as a whole, for a run that belongs to none of its projects.
pub async fn workspace_standing(
    store: &Store,
    workspace_id: &str,
    period: Period,
) -> StoreResult<Standing> {
    let rules = store.budget_rules().await?;
    let budgets = store.list_budgets().await?;
    let used = store
        .used_in_workspace(workspace_id, period.day, period.month)
        .await?;
    let one = |budget: &Budget| {
        let used = match budget.scope {
            BudgetScope::Daily => used.today,
            BudgetScope::Workspace if budget.scope_id.as_deref() == Some(workspace_id) => {
                used.workspace
            }
            _ => return None,
        };
        Some(LimitUse::new(
            budget.scope,
            used,
            budget.limit_tokens,
            &rules,
        ))
    };
    Ok(Standing {
        limits: budgets.iter().filter_map(one).collect(),
        rules,
    })
}

#[cfg(test)]
mod tests {
    use lodestone_domain::ProjectSettings;
    use lodestone_store::{NewProject, NewRun, DB_FILE_NAME};

    use super::*;

    fn at(limits: &[(BudgetScope, i64)]) -> Standing {
        let rules = BudgetRules::default();
        let one = |(scope, used): &(BudgetScope, i64)| LimitUse::new(*scope, *used, 100, &rules);
        Standing {
            limits: limits.iter().map(one).collect(),
            rules,
        }
    }

    #[test]
    fn the_strictest_limit_wins() {
        use BudgetScope::*;
        let standing = at(&[(Daily, 62), (Workspace, 58), (Project, 91), (Task, 46)]);
        assert_eq!(standing.strictest().map(|l| l.scope), Some(Project));
        assert_eq!(standing.may_start().unwrap_err().scope, Project);
        assert_eq!(at(&[]).may_start(), Ok(()));
        assert_eq!(at(&[]).for_run(RunKind::Plan, "opus"), Ok(None));
    }

    #[test]
    fn a_run_is_refused_from_90_and_stopped_at_100() {
        let work = |used| at(&[(BudgetScope::Daily, used)]).for_run(RunKind::Execute, "opus");
        assert_eq!(work(69), Ok(None));
        assert_eq!(work(70), Ok(Some("sonnet")));
        assert_eq!(work(89), Ok(Some("sonnet")));
        assert!(work(90).is_err());

        let go_on = |used| at(&[(BudgetScope::Daily, used)]).may_go_on();
        assert_eq!(go_on(99), Ok(()));
        assert!(go_on(100).is_err());
    }

    #[test]
    fn work_that_is_done_is_still_reviewed_until_100() {
        for kind in [RunKind::Verify, RunKind::Review] {
            let review = |used| at(&[(BudgetScope::Daily, used)]).for_run(kind, "haiku");
            assert_eq!(review(99), Ok(None));
            assert!(review(100).is_err());
        }
    }

    #[test]
    fn the_same_model_stays_when_the_user_wants_that() {
        let mut standing = at(&[(BudgetScope::Daily, 80)]);
        standing.rules.step_down = false;
        assert_eq!(standing.for_run(RunKind::Execute, "opus"), Ok(None));
    }

    #[test]
    fn the_reason_says_what_to_do() {
        let rules = BudgetRules::default();
        let daily = LimitUse::new(BudgetScope::Daily, 1_849_999, 2_000_000, &rules);
        let expected =
            "92% of today's budget is used, 1.84M of 2.00M tokens. Raise the limit, or go \
                        on tomorrow.";
        assert_eq!(daily.reason(), expected);
        let task = LimitUse::new(BudgetScope::Task, 950, 400_000, &rules).reason();
        assert!(task.contains("950 of 400k"), "{task}");
        // A real run had "119%, 5k of 5k tokens".
        let past = LimitUse::new(BudgetScope::Project, 5_999, 5_000, &rules).reason();
        assert!(past.contains("5.9k of 5k tokens"), "{past}");
    }

    #[tokio::test]
    async fn only_the_limits_of_this_project_apply() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join(DB_FILE_NAME)).await.unwrap();
        let mut projects = Vec::new();
        for name in ["billing-api", "web-app"] {
            let workspace = store.create_workspace(name, "").await.unwrap();
            let new = NewProject {
                workspace_id: workspace.id,
                name: name.into(),
                root_path: format!("/tmp/{name}"),
                stack_hint: String::new(),
                settings: ProjectSettings::default(),
            };
            projects.push(store.create_project(&new).await.unwrap());
        }
        for p in &projects {
            for (scope, id) in [
                (BudgetScope::Workspace, &p.workspace_id),
                (BudgetScope::Project, &p.id),
                (BudgetScope::Task, &p.id),
            ] {
                store.set_limit(scope, Some(id), Some(10)).await.unwrap();
            }
        }
        let daily = store.set_limit(BudgetScope::Daily, None, Some(20));
        daily.await.unwrap();
        let new = NewRun {
            project_id: projects[0].id.clone(),
            task_id: None,
            kind: RunKind::Route,
            model: "haiku".into(),
            log_path: None,
            packet: None,
        };
        let run = store.create_run(&new).await.unwrap();
        let usage = lodestone_domain::Usage {
            output_tokens: 9,
            ..Default::default()
        };
        store.set_run_usage(&run.id, &usage).await.unwrap();

        let found = |standing: Standing| -> Vec<(BudgetScope, i64)> {
            let limits = standing.limits.iter();
            limits.map(|l| (l.scope, l.percent)).collect()
        };
        use BudgetScope::*;
        let first = standing(&store, &projects[0].id, None, Period::now()).await;
        let expected = [(Daily, 45), (Project, 90), (Workspace, 90)];
        assert_eq!(found(first.unwrap()), expected);
        let second = standing(&store, &projects[1].id, Some("t"), Period::now()).await;
        let expected = [(Daily, 45), (Project, 0), (Task, 0), (Workspace, 0)];
        assert_eq!(found(second.unwrap()), expected);
        let whole = workspace_standing(&store, &projects[0].workspace_id, Period::now()).await;
        assert_eq!(found(whole.unwrap()), [(Daily, 45), (Workspace, 90)]);
        // Tomorrow, and next month.
        let later = Period {
            day: i64::MAX,
            month: i64::MAX,
        };
        let later = standing(&store, &projects[0].id, None, later).await;
        assert!(found(later.unwrap())
            .iter()
            .all(|(_, percent)| *percent == 0));
    }
}
