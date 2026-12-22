//! What a limit does to the work on tasks. Claude Code is faked, git and the project's commands are
//! real. Every faked run uses 15 tokens, unless it says something else.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::{ends_with, review, works, write, Setup, LIMIT};
use lodestone_domain::{
    BudgetRules, BudgetScope, Project, ProjectStatus, RunExitStatus, Task, TaskStatus,
};
use lodestone_git::Git;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::RunSpec;
use lodestone_store::NewTask;
use serde_json::json;

/// Ten messages of 2,000 tokens each, then the result.
const LONG_RUN: &str = include_str!("../../lodestone-runner/tests/fixtures/budget.jsonl");

struct Work {
    setup: Setup,
    scheduler: Scheduler,
}

impl Work {
    async fn new() -> Self {
        let setup = Setup::new().await;
        let trust = setup.store.trust_project(&setup.project.id).await;
        trust.expect("the test can be set up");
        Self {
            scheduler: Scheduler::new(setup.store.clone()),
            setup,
        }
    }

    /// A task that may change one folder.
    async fn task(&self, folder: &str) -> Task {
        let new = NewTask {
            project_id: self.setup.project.id.clone(),
            title: format!("Change {folder}"),
            scope_paths: vec![format!("{folder}/**")],
            acceptance_criteria: vec!["The folder has a file".into()],
            ..Default::default()
        };
        self.setup
            .store
            .create_task(&new)
            .await
            .expect("the test can be set up")
    }

    async fn limit(&self, scope: BudgetScope, tokens: i64) {
        let project = &self.setup.project;
        let id = match scope {
            BudgetScope::Daily => None,
            BudgetScope::Workspace => Some(project.workspace_id.as_str()),
            BudgetScope::Project | BudgetScope::Task => Some(project.id.as_str()),
        };
        let set = self.setup.store.set_limit(scope, id, Some(tokens)).await;
        set.expect("the test can be set up");
    }

    async fn start(&self, runner: &FakeRunner) -> Result<Project, TaskError> {
        let tasks = TaskLoop::new(self.setup.planner(runner), Git).with_limit(LIMIT);
        let id = &self.setup.project.id;
        self.scheduler.start(tasks, id, |_| {}).await
    }

    /// Works until nothing goes on any more.
    async fn run(&self, runner: &FakeRunner) -> Project {
        self.start(runner).await.expect("the test can be set up");
        let id = &self.setup.project.id;
        let limit = Duration::from_secs(30);
        assert!(self.scheduler.wait(id, limit).await, "it ends");
        self.setup
            .store
            .get_project(id)
            .await
            .expect("the test can be set up")
    }

    async fn now(&self, task: &Task) -> Task {
        self.setup
            .store
            .get_task(&task.id)
            .await
            .expect("the test can be set up")
    }
}

/// Does every task as it should be.
fn does(spec: &RunSpec) -> FakeScript {
    if spec.json_schema.is_some() {
        return review(true, "Yes.");
    }
    let text = spec.prompt.split("Change ").nth(1).unwrap_or_default();
    let folder: String = text.chars().take_while(|c| c.is_alphanumeric()).collect();
    works(move |p| write(p, &format!("{folder}/a.txt"), "x\n"))
}

#[tokio::test]
async fn near_the_limit_the_project_pauses_and_says_why() {
    for scope in [
        BudgetScope::Daily,
        BudgetScope::Workspace,
        BudgetScope::Project,
    ] {
        let work = Work::new().await;
        let first = work.task("a").await;
        let second = work.task("b").await;
        // A task and its review are 30 tokens: 90 % of 33.
        work.limit(scope, 33).await;
        let project = work.run(&FakeRunner::answering(does)).await;
        assert_eq!(project.status, ProjectStatus::Paused);
        let reason = project.status_reason.unwrap();
        assert!(reason.contains("90% of"), "{reason}");
        assert_eq!(work.now(&first).await.status, TaskStatus::Done);
        let second = work.now(&second).await;
        assert_eq!((second.status, second.attempts), (TaskStatus::Ready, 0));

        // "Resume" says why at once, and leaves the project as it is.
        let refused = work.start(&FakeRunner::default()).await.unwrap_err();
        assert!(refused.to_string().contains("Raise the limit"), "{refused}");
        let project = work.setup.store.get_project(&project.id).await.unwrap();
        assert_eq!(project.status, ProjectStatus::Paused);
        assert_eq!(project.status_reason, Some(reason));

        work.limit(scope, 1_000).await;
        let project = work.run(&FakeRunner::answering(does)).await;
        assert_eq!(project.status, ProjectStatus::Completed);
    }
}

#[tokio::test]
async fn a_session_at_the_limit_is_stopped_and_its_task_can_start_again() {
    let work = Work::new().await;
    let task = work.task("a").await;
    work.limit(BudgetScope::Project, 5_000).await;
    let long = || FakeScript::from_text(LONG_RUN).with_delay(Duration::from_millis(20));
    let project = work.run(&FakeRunner::new([long()])).await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let reason = project.status_reason.unwrap();
    assert!(
        reason.contains("this month's budget of the project"),
        "{reason}"
    );
    let task = work.now(&task).await;
    assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
    let runs = work.setup.store.list_task_runs(&task.id).await.unwrap();
    assert_eq!(runs[0].exit_status, RunExitStatus::BudgetStopped);
}

#[tokio::test]
async fn a_task_over_its_own_limit_needs_a_person_and_the_others_go_on() {
    let work = Work::new().await;
    let greedy = work.task("a").await;
    let other = work.task("b").await;
    work.limit(BudgetScope::Task, 5_000).await;
    let runner = FakeRunner::answering(|spec| {
        if spec.prompt.contains("Change a") {
            FakeScript::from_text(LONG_RUN).with_delay(Duration::from_millis(20))
        } else {
            does(spec)
        }
    });
    let project = work.run(&runner).await;
    assert_eq!(work.now(&other).await.status, TaskStatus::Done);
    let greedy = work.now(&greedy).await;
    assert_eq!(greedy.status, TaskStatus::NeedsHuman);
    let reason = greedy.status_reason.unwrap();
    assert!(reason.contains("the budget for one task"), "{reason}");
    let expected = format!("{} needs you.", greedy.key);
    assert_eq!(project.status_reason, Some(expected));
}

#[tokio::test]
async fn a_refused_attempt_is_not_tried_again_near_the_tasks_limit() {
    let work = Work::new().await;
    let task = work.task("a").await;
    work.limit(BudgetScope::Task, 33).await;
    let runner = FakeRunner::answering(|spec| {
        if spec.json_schema.is_some() {
            review(false, "No.")
        } else {
            does(spec)
        }
    });
    work.run(&runner).await;
    assert_eq!(runner.specs().len(), 2, "one attempt and its review");
    let task = work.now(&task).await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    assert!(task.status_reason.unwrap().contains("90% of the budget"));
}

#[tokio::test]
async fn work_that_cannot_be_reviewed_waits_for_the_person() {
    let work = Work::new().await;
    let task = work.task("a").await;
    // The session uses all of it, and is done.
    work.limit(BudgetScope::Daily, 15).await;
    let project = work.run(&FakeRunner::answering(does)).await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let task = work.now(&task).await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    let reason = task.status_reason.unwrap();
    assert!(reason.contains("was not reviewed"), "{reason}");
    assert_eq!(task.summary.as_deref(), Some("Added the rate."));

    let folder = work.setup.dir.path();
    let accepted = work.scheduler.accept(&Git, folder, &task.id).await;
    let accepted = accepted.unwrap();
    assert_eq!(accepted.status, TaskStatus::Done);
    assert!(accepted.commit_sha.is_some());
}

#[tokio::test]
async fn work_is_still_reviewed_between_90_and_100_percent() {
    let work = Work::new().await;
    let task = work.task("a").await;
    // 15 of 16 tokens are 93 % after the session.
    work.limit(BudgetScope::Daily, 16).await;
    let project = work.run(&FakeRunner::answering(does)).await;
    assert_eq!(work.now(&task).await.status, TaskStatus::Done);
    assert_eq!(project.status, ProjectStatus::Completed);
}

#[tokio::test]
async fn a_cheaper_model_does_the_tasks_near_a_limit() {
    let work = Work::new().await;
    work.task("a").await;
    work.task("b").await;
    let rules = BudgetRules {
        warn_pct: 50,
        ..Default::default()
    };
    work.setup.store.set_budget_rules(&rules).await.unwrap();
    // 30 of 60 tokens are 50 % after the first task.
    work.limit(BudgetScope::Workspace, 60).await;
    let runner = FakeRunner::answering(does);
    work.run(&runner).await;
    let specs = runner.specs();
    let models: Vec<_> = specs.iter().map(|s| s.model.as_deref()).collect();
    let (sonnet, haiku) = (Some("sonnet"), Some("haiku"));
    assert_eq!(models, [sonnet, haiku, haiku, haiku]);
}

#[tokio::test]
async fn a_sign_in_that_is_missing_is_not_a_question_of_budget() {
    let work = Work::new().await;
    work.task("a").await;
    work.limit(BudgetScope::Daily, 1_000).await;
    let result = json!({"subtype": "success", "is_error": true, "result": "Not signed in"});
    let project = work.run(&FakeRunner::new([ends_with(result)])).await;
    assert_eq!(project.status_reason.as_deref(), Some("Not signed in"));
}
