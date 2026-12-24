//! A request that is done at once, without a plan.
#![cfg(unix)]

mod common;

use std::time::{Duration, Instant};

use common::{changed, git, works, write, Setup, LIMIT};
use lodestone_domain::verify::{CheckKind, CheckStatus};
use lodestone_domain::{ProjectStatus, TaskStatus, TaskWay};
use lodestone_git::Git;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::FakeRunner;

#[tokio::test]
async fn a_quick_request_is_one_session_and_starts_nothing_else() {
    let setup = Setup::new().await;
    let store = &setup.store;
    store.trust_project(&setup.project.id).await.unwrap();
    // It belongs to a plan that nobody started.
    let other = setup.task().await;
    let main = git(setup.root(), &["rev-parse", "main"]);
    let words = "Name the rate\n\nAnd break the check, which nobody asked for.";
    let task = store
        .add_request(&setup.project.id, words, TaskWay::Quick)
        .await
        .unwrap();
    assert_eq!(
        (task.title.as_str(), task.way),
        ("Name the rate", TaskWay::Quick)
    );

    // A second session would find no script and fail.
    let runner = FakeRunner::new([works(|p| {
        write(p, "invoice.txt", "total, rate\n");
        write(p, "broken", "");
    })]);
    let scheduler = Scheduler::new(store.clone());
    let tasks = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    let clicked = Instant::now();
    scheduler.start_request(tasks, &task, |_| {}).await.unwrap();
    assert!(scheduler.wait(&setup.project.id, LIMIT).await);
    println!(
        "from the click to the commit, without Claude Code: {:?}",
        clicked.elapsed()
    );
    assert!(clicked.elapsed() < Duration::from_secs(5));

    let done = store.get_task(&task.id).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    assert_eq!(runner.specs().len(), 1);
    assert!(runner.specs()[0].prompt.contains("And break the check"));
    let runs = store.list_task_runs(&task.id).await.unwrap();
    let report = runs[0].report.as_ref().unwrap();
    let is = |kind, status| {
        report
            .checks
            .iter()
            .any(|c| c.kind == kind && c.status == status)
    };
    assert!(is(CheckKind::Scope, CheckStatus::Passed));
    assert!(
        is(CheckKind::Test, CheckStatus::Skipped) && is(CheckKind::Review, CheckStatus::Skipped)
    );

    // On the branch that the user has, in their folder. Nothing is committed there, and the plan is as it was.
    assert_eq!(store.branch_for_task(&task).await.unwrap(), "main");
    assert_eq!(
        git(setup.root(), &["branch", "--format=%(refname)"]),
        "refs/heads/main"
    );
    assert_ne!(changed(setup.root()), "");
    assert_eq!(git(setup.root(), &["rev-parse", "main"]), main);
    let other = store.get_task(&other.id).await.unwrap();
    assert!(matches!(other.status, TaskStatus::Todo | TaskStatus::Ready));
    let project = store.get_project(&setup.project.id).await.unwrap();
    assert_eq!(project.status, ProjectStatus::Paused);
}
