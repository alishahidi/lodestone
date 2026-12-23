//! What a limit does to the work on tasks. Claude Code is faked, git and the project's commands are
//! real. Every faked run uses 15 tokens, unless it says something else.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::{ends_with, review, works, write, write_program, Setup, LIMIT};
use lodestone_domain::verify::{CheckKind, CheckStatus};
use lodestone_domain::{
    BudgetRules, BudgetScope, Project, ProjectStatus, RunExitStatus, Task, TaskStatus,
};
use lodestone_git::Git;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::schedule::{Scheduler, WorkEvent};
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::RunSpec;
use lodestone_store::NewTask;
use serde_json::json;

/// Ten messages of 2,000 tokens each, then the result.
const LONG_RUN: &str = include_str!("../../lodestone-runner/tests/fixtures/budget.jsonl");

struct Work {
    /// How many tasks there are. Two that are made in the same moment have no order without it.
    tasks: std::sync::atomic::AtomicI64,
    setup: Setup,
    scheduler: Scheduler,
}

impl Work {
    async fn new() -> Self {
        let setup = Setup::new().await;
        let trust = setup.store.trust_project(&setup.project.id).await;
        trust.expect("the test can be set up");
        Self {
            tasks: Default::default(),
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
            order: self
                .tasks
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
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

/// Sessions that work, without the reviews.
fn sessions(runner: &FakeRunner) -> Vec<RunSpec> {
    let mut specs = runner.specs();
    specs.retain(|s| s.json_schema.is_none());
    specs
}

#[tokio::test]
async fn work_that_was_not_reviewed_is_reviewed_when_it_is_tried_again() {
    let work = Work::new().await;
    let task = work.task("a").await;
    work.limit(BudgetScope::Daily, 15).await;
    let runner = FakeRunner::answering(does);
    work.run(&runner).await;
    let refused = work.now(&task).await;
    assert_eq!(refused.status, TaskStatus::NeedsHuman);
    let reason = refused.status_reason.unwrap();
    assert!(reason.contains("\"Try again\""), "{reason}");

    // Lodestone is closed in between, and the limit is not raised enough at first.
    work.scheduler.retry(&task.id, "").await.unwrap();
    let (store, folder) = (&work.setup.store, work.setup.dir.path());
    lodestone_orchestrator::recover::recover(store, &Git, folder)
        .await
        .unwrap();
    work.limit(BudgetScope::Daily, 1_000).await;
    let project = work.run(&runner).await;
    assert_eq!(project.status, ProjectStatus::Completed);
    let done = work.now(&task).await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.summary.as_deref(), Some("Added the rate."));
    assert_eq!(
        sessions(&runner).len(),
        1,
        "work that is paid for is done again"
    );
    let shown = common::git(
        std::path::Path::new(&project.root_path),
        &["show", "--stat", done.commit_sha.as_deref().unwrap()],
    );
    assert!(shown.contains("a/a.txt"), "{shown}");
}

#[tokio::test]
async fn work_that_was_not_reviewed_starts_from_nothing_when_the_person_says_something() {
    let work = Work::new().await;
    let task = work.task("a").await;
    work.limit(BudgetScope::Daily, 15).await;
    let runner = FakeRunner::answering(does);
    work.run(&runner).await;
    work.scheduler
        .retry(&task.id, "Use another name.")
        .await
        .unwrap();
    work.limit(BudgetScope::Daily, 1_000).await;
    work.run(&runner).await;
    assert_eq!(work.now(&task).await.status, TaskStatus::Done);
    let sessions = sessions(&runner);
    assert_eq!(sessions.len(), 2);
    assert!(sessions[1].prompt.contains("Use another name."));
}

/// A session with a step, after which it reads what the user said.
fn reads_a_message() -> FakeScript {
    let call = json!({"type": "tool_use", "id": "a", "name": "Bash", "input": {"command": "ls"}});
    let result = json!({"type": "tool_result", "tool_use_id": "a", "content": "x"});
    let lines = [
        json!({"type": "system", "subtype": "init", "session_id": "s"}),
        json!({"type": "assistant", "message": {"id": "a", "content": [call]}}),
        json!({"type": "user", "message": {"content": [result]}}),
    ];
    let mut script = works(|p| write(p, "a/a.txt", "y\n"));
    let lines = lines.iter().map(ToString::to_string);
    script.lines = lines.chain(script.lines).collect();
    script.with_delay(Duration::from_millis(20))
}

#[tokio::test]
async fn a_message_to_work_that_waits_for_its_review_is_read_first() {
    let work = Work::new().await;
    let task = work.task("a").await;
    work.limit(BudgetScope::Daily, 15).await;
    let runner = FakeRunner::answering(|spec| {
        if spec.json_schema.is_some() {
            return does(spec);
        }
        reads_a_message()
    });
    work.run(&runner).await;
    work.scheduler.retry(&task.id, "").await.unwrap();
    // It comes while the task is prepared for the review.
    let store = &work.setup.store;
    let id = &task.id;
    let reason = work.now(&task).await.status_reason;
    let to = |status| store.set_task_status(id, status, reason.as_deref());
    to(TaskStatus::InProgress).await.unwrap();
    store.add_message(id, "Also the README.").await.unwrap();
    to(TaskStatus::Ready).await.unwrap();
    work.limit(BudgetScope::Daily, 1_000).await;
    work.run(&runner).await;
    assert_eq!(work.now(&task).await.status, TaskStatus::Done);
    let sessions = sessions(&runner);
    assert_eq!(sessions.len(), 2);
    assert!(sessions[1].resume.is_some(), "the same one goes on");
    let messages = store.list_messages(id).await.unwrap();
    assert!(messages.iter().all(|m| m.heard_at.is_some()));
}

#[tokio::test]
async fn an_attempt_after_a_budget_pause_still_knows_what_was_wrong() {
    let work = Work::new().await;
    work.task("a").await;
    // One attempt and its review are 30 tokens.
    work.limit(BudgetScope::Daily, 33).await;
    let runner = FakeRunner::answering(|spec| {
        if spec.json_schema.is_some() {
            review(false, "The rate is missing in the footer.")
        } else {
            does(spec)
        }
    });
    work.run(&runner).await;
    work.limit(BudgetScope::Daily, 1_000).await;
    work.run(&runner).await;
    let second = &sessions(&runner)[1];
    assert!(second.prompt.contains("The rate is missing in the footer."));
}

#[tokio::test]
async fn the_checks_of_work_without_a_review_are_kept() {
    let work = Work::new().await;
    let task = work.task("a").await;
    work.limit(BudgetScope::Daily, 15).await;
    work.run(&FakeRunner::answering(does)).await;
    let runs = work.setup.store.list_task_runs(&task.id).await.unwrap();
    let report = runs[0].report.as_ref().unwrap();
    let status = |kind| {
        report
            .checks
            .iter()
            .find(|c| c.kind == kind)
            .unwrap()
            .status
    };
    assert_eq!(status(CheckKind::Test), CheckStatus::Passed);
    assert_eq!(status(CheckKind::Review), CheckStatus::Skipped);
}

#[tokio::test]
async fn a_limit_raised_while_a_session_ends_lets_the_project_go_on() {
    let work = Work::new().await;
    work.task("a").await;
    work.limit(BudgetScope::Daily, 100).await;
    // It reports 500 tokens, and needs a second to end when it is asked to.
    let program = work.setup.dir.path().join("claude");
    let text = r#"#!/bin/sh
read -r prompt
trap 'sleep 1; exit 143' TERM
echo '{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-5","content":[],"usage":{"input_tokens":500,"output_tokens":0}}}'
while :; do sleep 0.1; done
"#;
    write_program(&program, text);
    let runner = lodestone_runner::ClaudeRunner::new(program);
    let store = &work.setup.store;
    let tasks = || {
        let folder = work.setup.dir.path();
        let planner = lodestone_planner::run::Planner::new(runner.clone(), store.clone(), folder);
        TaskLoop::new(planner, Git).with_limit(LIMIT)
    };
    let id = &work.setup.project.id;
    work.scheduler.start(tasks(), id, |_| {}).await.unwrap();
    while store.used_since(0).await.unwrap() < 500 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    // The person raises the limit, and presses "Resume".
    work.limit(BudgetScope::Daily, 1_000_000).await;
    let resumed = work.scheduler.start(tasks(), id, |_| {}).await.unwrap();
    assert_eq!(resumed.status, ProjectStatus::Running);
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let project = store.get_project(id).await.unwrap();
    work.scheduler.stop(id).await.unwrap();
    work.scheduler.wait(id, Duration::from_secs(20)).await;
    assert_eq!(
        project.status,
        ProjectStatus::Running,
        "{:?}",
        project.status_reason
    );
}

#[tokio::test]
async fn a_task_that_is_over_its_limit_is_refused_before_its_project_is_built() {
    let work = Work::new().await;
    let task = work.task("a").await;
    let count = work.setup.dir.path().join("count");
    let mut settings = work.setup.project.settings.clone();
    settings.verify.test = Some(format!("echo x >> '{}'", count.display()));
    let store = &work.setup.store;
    let id = &work.setup.project.id;
    store.update_project_settings(id, &settings).await.unwrap();
    work.limit(BudgetScope::Task, 15).await;
    work.run(&FakeRunner::answering(does)).await;
    let runs = || std::fs::read_to_string(&count).unwrap().lines().count();
    let before = runs();
    // Tried again without another limit: nothing can start.
    work.scheduler.retry(&task.id, "Again.").await.unwrap();
    let runner = FakeRunner::answering(does);
    work.run(&runner).await;
    assert_eq!(runner.specs().len(), 0);
    assert_eq!(runs(), before, "the project's tests ran for nothing");
    let task = work.now(&task).await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    assert!(task
        .status_reason
        .unwrap()
        .contains("the budget for one task"));
}

#[tokio::test]
async fn at_a_limit_the_next_task_is_not_even_prepared() {
    let work = Work::new().await;
    work.task("a").await;
    let second = work.task("b").await;
    work.limit(BudgetScope::Daily, 33).await;
    let steps = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let heard = steps.clone();
    let tasks = TaskLoop::new(work.setup.planner(&FakeRunner::answering(does)), Git);
    let id = &work.setup.project.id;
    let on_event = move |event| {
        if let WorkEvent::Progress { task_id, .. } = event {
            heard.lock().expect("the test can be set up").push(task_id);
        }
    };
    let tasks = tasks.with_limit(LIMIT);
    work.scheduler.start(tasks, id, on_event).await.unwrap();
    assert!(work.scheduler.wait(id, Duration::from_secs(30)).await);
    let steps = steps.lock().unwrap();
    assert!(!steps.is_empty() && !steps.contains(&second.id));
}
