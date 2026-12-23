//! What was done in a project between two moments, for its report.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::entities::{Id, Project, Run, Task, Timestamp};
use crate::enums::{RunExitStatus, RunKind, TaskStatus};

/// What some runs took. They count for the moment they started, as on the Budget screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Effort {
    /// How long the runs went on, one after the other.
    pub time: i64,
    /// Tokens as budgets count them.
    pub tokens: i64,
    /// Cost, as Claude Code reports it.
    pub cost_usd: f64,
}

impl Effort {
    fn add(&mut self, run: &Run, weight: f64) {
        // A look at a session goes on beside it. One that ended with Lodestone counts until it was last heard of.
        if run.kind != RunKind::Watch {
            self.time += (run.ended_at.unwrap_or(run.updated_at) - run.started_at).max(0);
        }
        self.tokens += run.usage.weighted_tokens(weight);
        self.cost_usd += run.usage.cost_usd;
    }
}

/// A task that was worked on or finished in that time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TaskReport {
    /// The task.
    pub id: Id,
    /// Its key, such as `BIL-3`.
    pub key: String,
    /// Its title.
    pub title: String,
    /// When it was done. `None` when that was not in this time, or it is not done.
    pub done_at: Option<Timestamp>,
    /// The commit with its work, when it was done in this time.
    pub commit: Option<String>,
    /// Sessions that worked on it in this time.
    pub attempts: i64,
    /// What it took in this time.
    pub effort: Effort,
}

/// A session whose work was not good enough, or that did not end well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Failure {
    /// The task.
    pub task_id: Id,
    /// Its key.
    pub key: String,
    /// When the session ended.
    pub at: Timestamp,
    /// How it ended. A success here means that the checks failed afterwards.
    pub exit_status: RunExitStatus,
    /// What went wrong, in the words of the checks or of the run. Can be empty.
    pub reason: String,
    /// What became of the task until now.
    pub status: TaskStatus,
}

/// What was done in a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectReport {
    /// The project.
    pub project_id: Id,
    /// Its name.
    pub name: String,
    /// The tasks: first those that were done, in that order, and then the others.
    pub tasks: Vec<TaskReport>,
    /// What belongs to no task, such as planning.
    pub other: Effort,
    /// The oldest first.
    pub failures: Vec<Failure>,
}

/// Why a session that worked on a task failed, if it did. The user's own stop is no failure.
fn failure(run: &Run) -> Option<String> {
    use RunExitStatus::{Drifted, Failed, LoopDetected, MaxTurns};
    if matches!(run.exit_status, Failed | Drifted | LoopDetected | MaxTurns) {
        return Some(run.error.clone().unwrap_or_default());
    }
    let report = run.report.as_ref()?;
    let missing = || report.unavailable().map(|c| c.detail.clone());
    Some(report.reason())
        .filter(|r| !r.is_empty())
        .or_else(missing)
}

/// Puts the report of a project together. `runs` started in that time, and `done` says when a task was done in it.
pub fn project_report(
    project: &Project,
    tasks: &[Task],
    runs: &[Run],
    done: &HashMap<Id, Timestamp>,
) -> ProjectReport {
    let weight = project.settings.cache_read_weight;
    let by_id: HashMap<&str, &Task> = tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut found: BTreeMap<&str, TaskReport> = BTreeMap::new();
    let mut other = Effort::default();
    let mut failures = Vec::new();
    // Only what is still done. The user may have sent it back since.
    let done_at = |t: &Task| {
        done.get(&t.id)
            .copied()
            .filter(|_| t.status == TaskStatus::Done)
    };
    let empty = |t: &Task| TaskReport {
        id: t.id.clone(),
        key: t.key.clone(),
        title: t.title.clone(),
        done_at: done_at(t),
        commit: t.commit_sha.clone().filter(|_| done_at(t).is_some()),
        attempts: 0,
        effort: Effort::default(),
    };
    for task in tasks.iter().filter(|t| done_at(t).is_some()) {
        found.insert(&task.id, empty(task));
    }
    for run in runs {
        let Some(task) = run.task_id.as_deref().and_then(|id| by_id.get(id)) else {
            other.add(run, weight);
            continue;
        };
        let entry = found.entry(&task.id).or_insert_with(|| empty(task));
        entry.effort.add(run, weight);
        if !run.kind.is_work() {
            continue;
        }
        entry.attempts += 1;
        if let Some(reason) = failure(run) {
            failures.push(Failure {
                task_id: task.id.clone(),
                key: task.key.clone(),
                at: run.ended_at.unwrap_or(run.updated_at),
                exit_status: run.exit_status,
                reason,
                status: task.status,
            });
        }
    }
    let mut tasks: Vec<TaskReport> = found.into_values().collect();
    tasks.sort_by_key(|t| (t.done_at.is_none(), t.done_at));
    failures.sort_by_key(|f| f.at);
    ProjectReport {
        project_id: project.id.clone(),
        name: project.name.clone(),
        tasks,
        other,
        failures,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::Usage;
    use crate::enums::ProjectStatus;
    use crate::readiness::tests::task as any_task;
    use crate::settings::ProjectSettings;
    use crate::verify::{Check, CheckKind, CheckStatus, Report};

    fn project() -> Project {
        Project {
            id: "p".into(),
            workspace_id: "w".into(),
            name: "billing-api".into(),
            root_path: "/tmp/billing-api".into(),
            stack_hint: String::new(),
            key_prefix: "BIL".into(),
            status: ProjectStatus::Running,
            status_reason: None,
            settings: ProjectSettings::default(),
            trusted_at: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn task(id: &str, status: TaskStatus) -> Task {
        Task {
            commit_sha: Some(format!("sha-{id}")),
            ..any_task(id, None, 0, status, &[])
        }
    }

    /// A run of 100 tokens and 1,000 from the cache, which count as 100 more. It took 10.
    fn run(task: Option<&str>, kind: RunKind, at: i64) -> Run {
        Run {
            id: format!("r{at}"),
            project_id: "p".into(),
            task_id: task.map(Into::into),
            kind,
            model: "sonnet".into(),
            session_id: None,
            started_at: at,
            ended_at: Some(at + 10),
            exit_status: RunExitStatus::Success,
            usage: Usage {
                output_tokens: 100,
                cache_read_tokens: 1000,
                cost_usd: 0.5,
                ..Usage::default()
            },
            log_path: None,
            error: None,
            report: None,
            created_at: at,
            updated_at: at + 5,
        }
    }

    fn report_of(tasks: &[Task], runs: &[Run], done: &[(&str, i64)]) -> ProjectReport {
        let done = done.iter().map(|(id, at)| ((*id).to_owned(), *at));
        project_report(&project(), tasks, runs, &done.collect())
    }

    #[test]
    fn everything_that_was_used_is_in_it_once() {
        let tasks = [
            task("a", TaskStatus::Done),
            task("b", TaskStatus::InProgress),
            task("c", TaskStatus::Todo),
            task("d", TaskStatus::Done),
        ];
        let mut open = run(Some("b"), RunKind::Execute, 60);
        open.ended_at = None;
        let runs = [
            run(None, RunKind::Plan, 10),
            run(Some("a"), RunKind::Execute, 20),
            run(Some("a"), RunKind::Watch, 22),
            run(Some("a"), RunKind::Verify, 30),
            open,
        ];
        let found = report_of(&tasks, &runs, &[("a", 40), ("d", 15)]);
        let of = |t: &TaskReport| {
            (
                t.id.clone(),
                t.done_at,
                t.attempts,
                t.effort.time,
                t.effort.tokens,
            )
        };
        let rows: Vec<_> = found.tasks.iter().map(of).collect();
        // The one that was done without a run in this time is there too. The look at the session takes no time.
        assert_eq!(
            rows,
            [
                ("d".into(), Some(15), 0, 0, 0),
                ("a".into(), Some(40), 1, 20, 600),
                ("b".into(), None, 1, 5, 200),
            ]
        );
        assert_eq!(found.tasks[1].commit.as_deref(), Some("sha-a"));
        assert_eq!(found.tasks[2].commit, None);
        let other = Effort {
            time: 10,
            tokens: 200,
            cost_usd: 0.5,
        };
        assert_eq!(found.other, other);
        assert!(found.failures.is_empty());
    }

    #[test]
    fn a_task_that_was_sent_back_is_not_done() {
        let found = report_of(&[task("a", TaskStatus::Ready)], &[], &[("a", 40)]);
        assert!(found.tasks.is_empty());
    }

    #[test]
    fn failures_say_why_and_a_stop_by_the_user_is_none() {
        let checked = |at, status| Run {
            report: Some(Report {
                checks: vec![Check::new(CheckKind::Test, status, "2 failed")],
                criteria: vec![],
            }),
            ..run(Some("a"), RunKind::Execute, at)
        };
        let ended = |at, exit_status, error: Option<&str>| Run {
            exit_status,
            error: error.map(Into::into),
            ..run(Some("a"), RunKind::Execute, at)
        };
        let runs = [
            ended(50, RunExitStatus::MaxTurns, None),
            checked(10, CheckStatus::Failed),
            checked(20, CheckStatus::Passed),
            checked(30, CheckStatus::Unavailable),
            ended(40, RunExitStatus::Cancelled, Some("Stopped")),
            ended(45, RunExitStatus::Paused, None),
            Run {
                kind: RunKind::Verify,
                ..ended(60, RunExitStatus::Failed, Some("no answer"))
            },
        ];
        let found = report_of(&[task("a", TaskStatus::Done)], &runs, &[]);
        let said = found.failures.iter().map(|f| (f.at, f.reason.as_str()));
        assert_eq!(
            said.collect::<Vec<_>>(),
            [(20, "Tests: 2 failed"), (40, "2 failed"), (60, "")]
        );
        assert_eq!(found.tasks[0].attempts, 6);
    }
}
