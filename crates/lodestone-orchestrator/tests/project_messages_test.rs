//! What a task tells a linked project, and what becomes of that when its work is thrown away.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::session::Work;
use common::{git, review, works, write, Setup, LIMIT};
use lodestone_domain::{GoBack, LinkDraft, LinkKind, MessageState, Project, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::fake::FakeRunner;
use lodestone_store::NewProject;

const RENAMED: &str = "amount became amountMinor.";

/// Another project that uses the API of the first one.
async fn linked(setup: &Setup, name: &str) -> Project {
    let new = NewProject {
        workspace_id: setup.project.workspace_id.clone(),
        name: name.into(),
        root_path: setup.dir.path().join(name).display().to_string(),
        stack_hint: String::new(),
        settings: Default::default(),
    };
    let project = setup.store.create_project(&new).await;
    let project = project.expect("the test can be set up");
    let link = LinkDraft {
        from_id: setup.project.id.clone(),
        to_id: project.id.clone(),
        kind: LinkKind::Api,
        title: "Invoices".into(),
        note: String::new(),
        task_ids: Vec::new(),
    };
    let link = setup.store.create_link(link).await;
    link.expect("the test can be set up");
    project
}

async fn run(setup: &Setup, runner: &FakeRunner, task: &Task) -> Result<Task, TaskError> {
    let all = TaskLoop::new(setup.planner(runner), Git).with_limit(LIMIT);
    all.run(&task.id, &Stop::default(), |_| {}).await
}

async fn states(setup: &Setup, project: &Project) -> Vec<MessageState> {
    let all = setup.store.messages_for(&project.id).await;
    let all = all.expect("they can be read");
    all.iter().map(|m| m.state).collect()
}

#[tokio::test]
async fn work_that_starts_from_nothing_takes_back_what_the_earlier_one_told() {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.unwrap();
    let web = linked(&setup, "web-app").await;
    let task = setup.task().await;
    let leave = setup.store.leave_message(&task.id, &web.id, RENAMED);
    leave.await.unwrap();
    assert_eq!(states(&setup, &web).await, [MessageState::Held]);
    let change = works(|p| write(p, "invoice.txt", "total, rate\n"));
    let runner = FakeRunner::new([change, review(true, "Yes.")]);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert!(states(&setup, &web).await.is_empty());
    assert_eq!(git(setup.root(), &["status", "--short"]), "");
}

#[tokio::test]
async fn going_back_takes_back_what_was_told_after_the_checkpoint() {
    let steps = r#"
tool one Edit; echo "total, rate" > invoice.txt; result one
wait_for one
tool two Bash; mkdir -p src; echo two > src/two.txt; result two
wait_for two
"#;
    let work = Work::new(steps).await;
    let setup = &work.setup;
    let web = linked(setup, "web-app").await;
    let mobile = linked(setup, "mobile").await;
    work.start().await;
    work.has(2).await;
    let leave = |to: &Project| {
        let (store, from, to) = (setup.store.clone(), work.task.id.clone(), to.id.clone());
        async move { store.leave_message(&from, &to, RENAMED).await.unwrap() }
    };
    let moment = Duration::from_millis(5);
    tokio::time::sleep(moment).await;
    leave(&web).await;
    tokio::time::sleep(moment).await;
    work.go("one");
    let seen = work.has(3).await;
    work.is_at("two").await;
    tokio::time::sleep(moment).await;
    leave(&mobile).await;

    let (dir, how) = (setup.dir.path(), GoBack::Files);
    let gone = work
        .scheduler
        .go_back(&Git, dir, &work.task.id, &seen[2].id, how, None);
    gone.await.unwrap();
    assert_eq!(states(setup, &web).await, [MessageState::Held]);
    assert!(states(setup, &mobile).await.is_empty());
}
