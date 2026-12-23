//! Which tasks can run next.
//!
//! A task is ready when it is `todo` or `ready`, every dependency is `done`
//! (or `skipped` by the user), and the milestones before its own are finished.
//! Ready tasks are ordered by milestone order, then task order.

use std::collections::{HashMap, HashSet};

use crate::entities::{Id, Milestone, Task};
use crate::enums::{MilestoneStatus, TaskStatus};
use crate::scope::Scope;

/// True when every dependency of `task` satisfies it. Unknown dependency ids
/// count as unsatisfied, so a broken plan never runs out of order.
pub fn dependencies_satisfied(task: &Task, status_by_id: &HashMap<&str, TaskStatus>) -> bool {
    task.depends_on.iter().all(|dep| {
        status_by_id
            .get(dep.as_str())
            .is_some_and(|s| s.satisfies_dependency())
    })
}

/// What decides whether tasks can start.
struct Plan<'a> {
    tasks: &'a [Task],
    milestones: HashMap<&'a str, &'a Milestone>,
    status_by_id: HashMap<&'a str, TaskStatus>,
}

impl<'a> Plan<'a> {
    fn new(tasks: &'a [Task], milestones: &'a [Milestone]) -> Self {
        Self {
            tasks,
            milestones: milestones.iter().map(|m| (m.id.as_str(), m)).collect(),
            status_by_id: tasks.iter().map(|t| (t.id.as_str(), t.status)).collect(),
        }
    }

    fn milestone(&self, task: &Task) -> Option<&'a Milestone> {
        self.milestones.get(task.milestone_id.as_deref()?).copied()
    }

    fn waits_for_nothing(&self, task: &Task) -> bool {
        dependencies_satisfied(task, &self.status_by_id) && !self.is_held(task)
    }

    /// True while an earlier milestone of the same plan is not finished. A plan does not always
    /// name every dependency, but it does put its milestones in order. What waits for `task`
    /// itself does not count.
    fn is_held(&self, task: &Task) -> bool {
        let Some(own) = self.milestone(task) else {
            return false;
        };
        let before = |t: &&Task| {
            let other = self.milestone(t);
            other.is_some_and(|m| m.branch == own.branch && m.order < own.order)
        };
        let mut open = self.tasks.iter().filter(|t| !t.status.is_terminal());
        open.any(|t| before(&t) && !self.waits_for(t, &task.id))
    }

    /// True when `task` needs the one with this id, directly or through others.
    fn waits_for(&self, task: &Task, id: &str) -> bool {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut open: Vec<&str> = task.depends_on.iter().map(String::as_str).collect();
        while let Some(next) = open.pop() {
            if next == id {
                return true;
            }
            if seen.insert(next) {
                let needs = self.tasks.iter().filter(|t| t.id == next);
                open.extend(needs.flat_map(|t| t.depends_on.iter().map(String::as_str)));
            }
        }
        false
    }
}

/// Ready tasks in scheduling order (milestone order, then task order, then id).
pub fn ready_tasks<'a>(tasks: &'a [Task], milestones: &[Milestone]) -> Vec<&'a Task> {
    let plan = Plan::new(tasks, milestones);
    let mut ready: Vec<&Task> = tasks
        .iter()
        .filter(|t| matches!(t.status, TaskStatus::Todo | TaskStatus::Ready))
        .filter(|t| plan.waits_for_nothing(t))
        .collect();
    ready.sort_by_key(|t| {
        let milestone = plan.milestone(t).map_or(i64::MAX, |m| m.order);
        (milestone, t.order, t.id.clone())
    });
    ready
}

/// The tasks to start now, when those in `running` are being worked on and `places` may be at
/// once. No two that run together may change the same file, and none those of a paused task.
/// When some are `chosen`, no other one starts.
pub fn next_tasks<'a>(
    tasks: &'a [Task],
    milestones: &[Milestone],
    running: &[Id],
    places: usize,
    chosen: &[Id],
) -> Vec<&'a Task> {
    let is_running = |t: &&Task| running.contains(&t.id);
    // One that cannot be read may overlap with anything.
    let scope = |t: &Task| match t.is_research() {
        // It changes nothing, whatever paths it has.
        true => Scope::new(&[]).ok(),
        false => Scope::new(&t.scope_paths).ok(),
    };
    let apart = |one: &Option<Scope>, other: &Option<Scope>| match (one, other) {
        (Some(one), Some(other)) => !one.overlaps(other),
        _ => false,
    };
    let is_paused = |t: &&Task| t.status == TaskStatus::Paused;
    let paused = tasks.iter().filter(is_paused).filter(|t| !is_running(t));
    let mut free = places.saturating_sub(tasks.iter().filter(is_running).count());
    let mut taken: Vec<_> = tasks
        .iter()
        .filter(is_running)
        .chain(paused)
        .map(scope)
        .collect();
    let mut next = Vec::new();
    let may_start = |t: &&Task| is_chosen(t, chosen);
    for task in ready_tasks(tasks, milestones).into_iter().filter(may_start) {
        if free == 0 {
            break;
        }
        let own = scope(task);
        if !is_running(&task) && taken.iter().all(|other| apart(&own, other)) {
            taken.push(own);
            free -= 1;
            next.push(task);
        }
    }
    next
}

/// Whether a task is worked on when only the `chosen` ones are. None means all.
pub fn is_chosen(task: &Task, chosen: &[Id]) -> bool {
    chosen.is_empty() || chosen.contains(&task.id)
}

/// Tasks whose status should change because of what they wait for: `todo` tasks that became
/// runnable go to `ready`, and `ready` tasks that have to wait (e.g. after a revert) go back to
/// `todo`.
pub fn readiness_updates(tasks: &[Task], milestones: &[Milestone]) -> Vec<(Id, TaskStatus)> {
    let plan = Plan::new(tasks, milestones);
    tasks
        .iter()
        .filter_map(|t| match (t.status, plan.waits_for_nothing(t)) {
            (TaskStatus::Todo, true) => Some((t.id.clone(), TaskStatus::Ready)),
            (TaskStatus::Ready, false) => Some((t.id.clone(), TaskStatus::Todo)),
            _ => None,
        })
        .collect()
}

/// The status a milestone has because of its tasks.
pub fn milestone_status(id: &str, tasks: &[Task]) -> MilestoneStatus {
    let own = || {
        tasks
            .iter()
            .filter(|t| t.milestone_id.as_deref() == Some(id))
    };
    let untouched = |t: &Task| matches!(t.status, TaskStatus::Todo | TaskStatus::Ready);
    if own().all(untouched) {
        MilestoneStatus::Todo
    } else if own().all(|t| t.status.is_terminal()) {
        MilestoneStatus::Done
    } else {
        MilestoneStatus::InProgress
    }
}

/// True when every task is `done` or `skipped` (and there is at least one).
pub fn all_finished(tasks: &[Task]) -> bool {
    !tasks.is_empty() && tasks.iter().all(|t| t.status.is_terminal())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::enums::{MilestoneStatus, TaskSize};

    #[test]
    fn a_paused_task_keeps_its_files_but_no_place() {
        let mut tasks = [
            task("a", None, 0, TaskStatus::Paused, &[]),
            task("b", None, 1, TaskStatus::Ready, &[]),
            task("c", None, 2, TaskStatus::Ready, &[]),
        ];
        for (task, scope) in tasks.iter_mut().zip(["src/**", "src/a.rs", "docs/**"]) {
            task.scope_paths = vec![scope.into()];
        }
        let next = next_tasks(&tasks, &[], &[], 1, &[]);
        let ids: Vec<_> = next.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["c"]);
    }

    #[test]
    fn only_chosen_tasks_start_and_the_others_take_no_place() {
        let mut tasks = [
            task("a", None, 0, TaskStatus::Ready, &[]),
            task("b", None, 1, TaskStatus::Ready, &[]),
        ];
        for (task, scope) in tasks.iter_mut().zip(["src/**", "docs/**"]) {
            task.scope_paths = vec![scope.into()];
        }
        let next = |chosen: &[Id]| {
            let next = next_tasks(&tasks, &[], &[], 1, chosen);
            next.iter().map(|t| t.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(next(&["b".into()]), ["b"]);
        assert_eq!(next(&[]), ["a"]);
    }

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
            status,
            attempts: 0,
            summary: None,
            order,
            commit_sha: None,
            status_reason: None,
            feedback: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    /// Builds a milestone for tests.
    pub(crate) fn milestone(id: &str, order: i64) -> Milestone {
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
    fn research_is_in_nobodys_way() {
        let mut look = task("look", None, 0, Todo, &[]);
        look.tags = vec!["research".into()];
        let tasks = vec![
            task("a", None, 0, Todo, &[]),
            look,
            task("b", None, 1, Todo, &[]),
        ];
        let next = next_tasks(&tasks, &[], &[], 3, &[]);
        let ids: Vec<_> = next.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "look"], "b changes the files of a");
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
        let mut milestones = vec![milestone("m2", 2), milestone("m1", 1)];
        // Of another plan, so that it does not wait.
        milestones[0].branch = "lodestone/other".into();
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

    fn ids(tasks: &[&Task]) -> Vec<String> {
        tasks.iter().map(|t| t.id.clone()).collect()
    }

    #[test]
    fn a_milestone_waits_for_the_ones_before_it() {
        let milestones = [milestone("m1", 1), milestone("m2", 2)];
        let mut tasks = vec![
            task("a", Some("m1"), 0, NeedsHuman, &[]),
            task("b", Some("m1"), 1, Todo, &[]),
            task("c", Some("m2"), 0, Todo, &[]),
        ];
        assert_eq!(ids(&ready_tasks(&tasks, &milestones)), ["b"]);
        assert_eq!(
            readiness_updates(&tasks, &milestones),
            [("b".into(), Ready)]
        );
        (tasks[0].status, tasks[1].status) = (Skipped, Done);
        assert_eq!(ids(&ready_tasks(&tasks, &milestones)), ["c"]);
    }

    #[test]
    fn a_task_that_an_earlier_milestone_needs_does_not_wait_for_it() {
        let milestones = [milestone("m1", 1), milestone("m2", 2)];
        let tasks = [
            task("a", Some("m1"), 0, Todo, &["b"]),
            task("b", Some("m1"), 1, Todo, &["c"]),
            task("c", Some("m2"), 0, Todo, &[]),
            task("d", Some("m2"), 1, Todo, &[]),
        ];
        assert_eq!(ids(&ready_tasks(&tasks, &milestones)), ["c"]);
    }

    #[test]
    fn plans_do_not_wait_for_each_other() {
        let mut other = milestone("m2", 2);
        other.branch = "lodestone/other".into();
        let tasks = [
            task("a", Some("m1"), 0, NeedsHuman, &[]),
            task("b", Some("m2"), 0, Todo, &[]),
        ];
        let ready = ids(&ready_tasks(&tasks, &[milestone("m1", 1), other]));
        assert_eq!(ready, ["b"]);
    }

    #[test]
    fn the_next_tasks_fill_the_free_places_without_overlap() {
        let scoped = |id: &str, status, scope: &str| Task {
            scope_paths: vec![scope.into()],
            ..task(id, None, 0, status, &[])
        };
        let tasks = [
            scoped("a", InProgress, "src/**"),
            // Just started: its status is not written yet.
            scoped("b", Ready, "db/**"),
            scoped("c", Todo, "src/rates.rs"),
            scoped("d", Todo, "docs/**"),
            scoped("e", Todo, "docs/a.md"),
            scoped("f", Todo, "web/**"),
        ];
        let next = |running: &[&str], places| {
            let running: Vec<Id> = running.iter().map(|id| (*id).to_owned()).collect();
            ids(&next_tasks(&tasks, &[], &running, places, &[]))
        };
        assert_eq!(next(&["a", "b"], 3), ["d"]);
        assert_eq!(next(&["a", "b"], 4), ["d", "f"]);
        assert!(next(&["a", "b"], 2).is_empty());
        assert!(next(&["a", "b"], 1).is_empty(), "fewer places than before");
    }

    #[test]
    fn a_scope_that_cannot_be_read_runs_alone() {
        let mut broken = task("a", None, 0, Todo, &[]);
        broken.scope_paths = vec!["src/[".into()];
        let mut fine = task("b", None, 1, Todo, &[]);
        fine.scope_paths = vec!["docs/**".into()];
        let tasks = [broken, fine];
        assert_eq!(ids(&next_tasks(&tasks, &[], &[], 3, &[])), ["a"]);
        assert!(next_tasks(&tasks, &[], &["b".into()], 3, &[]).is_empty());
    }

    #[test]
    fn a_milestone_has_the_status_of_its_tasks() {
        let of = |statuses: &[TaskStatus]| {
            let tasks = statuses.iter().map(|s| task("a", Some("m"), 0, *s, &[]));
            milestone_status("m", &tasks.collect::<Vec<_>>())
        };
        assert_eq!(of(&[]), MilestoneStatus::Todo);
        assert_eq!(of(&[Todo, Ready]), MilestoneStatus::Todo);
        assert_eq!(of(&[Done, Todo]), MilestoneStatus::InProgress);
        assert_eq!(of(&[Verifying, Todo]), MilestoneStatus::InProgress);
        assert_eq!(of(&[Done, Skipped]), MilestoneStatus::Done);
    }

    #[test]
    fn updates_promote_and_demote() {
        let tasks = vec![
            task("a", None, 0, Todo, &[]),
            task("b", None, 1, Ready, &["a"]),
            task("c", None, 2, Done, &[]),
        ];
        let mut up = readiness_updates(&tasks, &[]);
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
