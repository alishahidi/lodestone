//! Which tasks can run next.
//!
//! A task is ready when it is `todo` or `ready` and every dependency is
//! `done` (or `skipped` by the user). Ready tasks are ordered by milestone
//! order, then task order.

use std::collections::HashMap;

use crate::entities::{Id, Milestone, Task};
use crate::enums::TaskStatus;

/// True when every dependency of `task` satisfies it. Unknown dependency ids
/// count as unsatisfied, so a broken plan never runs out of order.
pub fn dependencies_satisfied(task: &Task, status_by_id: &HashMap<&str, TaskStatus>) -> bool {
    task.depends_on.iter().all(|dep| {
        status_by_id
            .get(dep.as_str())
            .is_some_and(|s| s.satisfies_dependency())
    })
}

/// Ready tasks in scheduling order (milestone order, then task order, then id).
pub fn ready_tasks<'a>(tasks: &'a [Task], milestones: &[Milestone]) -> Vec<&'a Task> {
    let status_by_id: HashMap<&str, TaskStatus> =
        tasks.iter().map(|t| (t.id.as_str(), t.status)).collect();
    let milestone_order: HashMap<&str, i64> = milestones
        .iter()
        .map(|m| (m.id.as_str(), m.order))
        .collect();

    let mut ready: Vec<&Task> = tasks
        .iter()
        .filter(|t| matches!(t.status, TaskStatus::Todo | TaskStatus::Ready))
        .filter(|t| dependencies_satisfied(t, &status_by_id))
        .collect();

    ready.sort_by_key(|t| {
        let m = t
            .milestone_id
            .as_deref()
            .and_then(|id| milestone_order.get(id).copied())
            .unwrap_or(i64::MAX);
        (m, t.order, t.id.clone())
    });
    ready
}

/// Tasks whose status should change because of their dependencies:
/// `todo` tasks that became runnable go to `ready`, and `ready` tasks whose
/// dependencies are no longer satisfied (e.g. after a revert) go back to `todo`.
pub fn readiness_updates(tasks: &[Task]) -> Vec<(Id, TaskStatus)> {
    let status_by_id: HashMap<&str, TaskStatus> =
        tasks.iter().map(|t| (t.id.as_str(), t.status)).collect();
    tasks
        .iter()
        .filter_map(|t| {
            let ok = dependencies_satisfied(t, &status_by_id);
            match (t.status, ok) {
                (TaskStatus::Todo, true) => Some((t.id.clone(), TaskStatus::Ready)),
                (TaskStatus::Ready, false) => Some((t.id.clone(), TaskStatus::Todo)),
                _ => None,
            }
        })
        .collect()
}

/// True when every task is `done` or `skipped` (and there is at least one).
pub fn all_finished(tasks: &[Task]) -> bool {
    !tasks.is_empty() && tasks.iter().all(|t| t.status.is_terminal())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::enums::{MilestoneStatus, TaskSize};

    /// Builds a task for tests.
    pub(crate) fn task(
        id: &str,
        ms: Option<&str>,
        order: i64,
        status: TaskStatus,
        deps: &[&str],
    ) -> Task {
        Task {
            id: id.into(),
            key: String::new(),
            project_id: "p".into(),
            milestone_id: ms.map(Into::into),
            title: id.into(),
            description: String::new(),
            tags: vec![],
            size: TaskSize::S,
            scope_paths: vec!["src/**".into()],
            context_files: vec![],
            acceptance_criteria: vec!["works".into()],
            depends_on: deps.iter().map(|d| (*d).to_owned()).collect(),
            model: None,
            token_estimate: 1000,
            token_budget: 0,
            status,
            attempts: 0,
            summary: None,
            order,
            commit_sha: None,
            status_reason: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn milestone(id: &str, order: i64) -> Milestone {
        Milestone {
            id: id.into(),
            project_id: "p".into(),
            title: id.into(),
            goal: String::new(),
            order,
            branch: "lodestone/tasks".into(),
            status: MilestoneStatus::Todo,
            created_at: 0,
            updated_at: 0,
        }
    }

    use TaskStatus::*;

    #[test]
    fn task_with_no_deps_is_ready() {
        let tasks = vec![task("a", None, 0, Todo, &[])];
        let ids: Vec<_> = ready_tasks(&tasks, &[])
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["a"]);
    }

    #[test]
    fn waits_for_dependency() {
        let tasks = vec![
            task("a", None, 0, InProgress, &[]),
            task("b", None, 1, Todo, &["a"]),
        ];
        assert!(ready_tasks(&tasks, &[]).is_empty());
    }

    #[test]
    fn done_and_skipped_satisfy() {
        let tasks = vec![
            task("a", None, 0, Done, &[]),
            task("b", None, 1, Skipped, &[]),
            task("c", None, 2, Todo, &["a", "b"]),
        ];
        let ids: Vec<_> = ready_tasks(&tasks, &[])
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["c"]);
    }

    #[test]
    fn unknown_dependency_blocks() {
        let tasks = vec![task("a", None, 0, Todo, &["ghost"])];
        assert!(ready_tasks(&tasks, &[]).is_empty());
    }

    #[test]
    fn orders_by_milestone_then_task_order() {
        let milestones = vec![milestone("m2", 2), milestone("m1", 1)];
        let tasks = vec![
            task("late", Some("m2"), 0, Todo, &[]),
            task("second", Some("m1"), 5, Todo, &[]),
            task("first", Some("m1"), 1, Ready, &[]),
            task("loose", None, 0, Todo, &[]),
        ];
        let ids: Vec<_> = ready_tasks(&tasks, &milestones)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["first", "second", "late", "loose"]);
    }

    #[test]
    fn updates_promote_and_demote() {
        let tasks = vec![
            task("a", None, 0, Todo, &[]),
            task("b", None, 1, Ready, &["a"]),
            task("c", None, 2, Done, &[]),
        ];
        let mut up = readiness_updates(&tasks);
        up.sort();
        assert_eq!(up, vec![("a".into(), Ready), ("b".into(), Todo)]);
    }

    #[test]
    fn all_finished_needs_tasks() {
        assert!(!all_finished(&[]));
        assert!(all_finished(&[
            task("a", None, 0, Done, &[]),
            task("b", None, 0, Skipped, &[])
        ]));
        assert!(!all_finished(&[task("a", None, 0, Failed, &[])]));
    }
}
