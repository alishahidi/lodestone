//! Whether a plan fits in the limits, before it is approved. Pure.

use lodestone_domain::{BudgetRules, BudgetScope};
use serde::Serialize;

use crate::overview::LimitRow;
use crate::rules::percent;

/// A limit that a plan would come too close to, so that its work pauses before it is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlanWarning {
    /// Which limit.
    pub scope: BudgetScope,
    /// How much of it would be used after the plan, in whole percent. For a task, by the largest one.
    pub percent: i64,
    /// How many tasks come too close to it. For a limit of all of them together, that is every task.
    pub tasks: i64,
}

/// Compares what the tasks of a plan are expected to use with the limits. `planned` is what the
/// project's open tasks still need: they run too. What other projects plan is not counted, because
/// nobody knows when they go on. A plan is too much from
/// where runs pause: the rest of its tasks would not start.
pub fn check_plan(
    limits: &[LimitRow],
    planned: i64,
    estimates: &[i64],
    rules: &BudgetRules,
) -> Vec<PlanWarning> {
    let is_near = |percent: i64| percent >= i64::from(rules.pause_pct);
    let total = estimates.iter().fold(0_i64, |a, b| a.saturating_add(*b));
    let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
    let warning = |row: &LimitRow| {
        let limit = row.limit.as_ref()?.limit;
        let (after, tasks) = if row.scope == BudgetScope::Task {
            // Each new task begins at zero.
            let large = estimates.iter().filter(|e| is_near(percent(**e, limit)));
            let largest = estimates.iter().max().copied().unwrap_or(0);
            (percent(largest, limit), count(large.count()))
        } else {
            let after = percent(
                row.used.saturating_add(planned).saturating_add(total),
                limit,
            );
            (after, count(estimates.len()))
        };
        (total > 0 && is_near(after)).then_some(PlanWarning {
            scope: row.scope,
            percent: after,
            tasks,
        })
    };
    limits.iter().filter_map(warning).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standing::LimitUse;

    fn row(scope: BudgetScope, used: i64, limit: Option<i64>) -> LimitRow {
        let rules = BudgetRules::default();
        LimitRow {
            scope,
            scope_id: None,
            name: None,
            used,
            limit: limit.map(|limit| LimitUse::new(scope, used, limit, &rules)),
        }
    }

    fn check(rows: &[LimitRow], estimates: &[i64]) -> Vec<(BudgetScope, i64, i64)> {
        let found = check_plan(rows, 0, estimates, &BudgetRules::default());
        found
            .iter()
            .map(|w| (w.scope, w.percent, w.tasks))
            .collect()
    }

    #[test]
    fn a_plan_is_too_much_from_where_runs_pause() {
        let project = [row(BudgetScope::Project, 500, Some(1_000))];
        assert_eq!(check(&project, &[200, 199]), []);
        let too_much = [(BudgetScope::Project, 90, 2)];
        assert_eq!(check(&project, &[200, 200]), too_much);
        let past = [(BudgetScope::Project, 150, 1)];
        assert_eq!(check(&project, &[1_000]), past);
    }

    #[test]
    fn each_task_counts_alone_against_the_limit_for_one() {
        // What another task used already says nothing about these.
        let task = [row(BudgetScope::Task, 390, Some(400))];
        assert_eq!(check(&task, &[300, 359]), []);
        let two = [(BudgetScope::Task, 125, 2)];
        assert_eq!(check(&task, &[360, 100, 500]), two);
    }

    #[test]
    fn only_limits_that_are_set_can_be_passed() {
        let rows = [
            row(BudgetScope::Daily, 10, Some(100)),
            row(BudgetScope::Workspace, 0, None),
            row(BudgetScope::Project, 99, Some(100)),
        ];
        let found = [(BudgetScope::Daily, 100, 1), (BudgetScope::Project, 189, 1)];
        assert_eq!(check(&rows, &[90]), found);
        // Without a plan there is nothing to say about it.
        assert_eq!(check(&rows, &[]), []);
    }

    #[test]
    fn open_tasks_count_for_the_limits_that_all_tasks_share() {
        let rows = [
            row(BudgetScope::Project, 100, Some(1_000)),
            row(BudgetScope::Task, 0, Some(1_000)),
        ];
        let found = check_plan(&rows, 600, &[200], &BudgetRules::default());
        let found: Vec<_> = found.iter().map(|w| (w.scope, w.percent)).collect();
        assert_eq!(found, [(BudgetScope::Project, 90)]);
        // Without a new plan there is nothing to approve.
        assert_eq!(check_plan(&rows, 950, &[], &BudgetRules::default()), []);
    }

    #[test]
    fn estimates_that_are_far_too_large_do_not_overflow() {
        let rows = [row(BudgetScope::Daily, i64::MAX, Some(1))];
        assert_eq!(check(&rows, &[i64::MAX, i64::MAX]).len(), 1);
    }
}
