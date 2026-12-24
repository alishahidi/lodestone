//! A task that the user works on by hand, and gives back. Claude Code is faked, git and the guard are real.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};

use common::{git, review, write, write_program, Setup, LIMIT};
use lodestone_domain::{ProjectStatus, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::by_hand::open;
use lodestone_orchestrator::guard::Programs;
use lodestone_orchestrator::recover::recover;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::FakeRunner;
use lodestone_store::NewTask;

/// The programs beside a session, and a Claude Code that only waits.
fn programs(data: &Path) -> (Programs, PathBuf) {
    let parts = data.join("parts");
    std::fs::create_dir_all(&parts).expect("the test can be set up");
    for name in ["lodestone-hook", "lodestone-mcp-server", "claude"] {
        write_program(&parts.join(name), "#!/bin/sh\nexec sleep 30\n");
    }
    (
        Programs::in_folder(&parts).expect("they are there"),
        parts.join("claude"),
    )
}

#[tokio::test]
async fn work_by_hand_is_kept_and_checked_like_any_other() {
    let setup = Setup::new().await;
    let (store, data) = (&setup.store, setup.dir.path());
    store.trust_project(&setup.project.id).await.unwrap();
    let task = setup.task().await;
    store
        .set_task_status(&task.id, TaskStatus::Ready, None)
        .await
        .unwrap();
    let (programs, claude) = programs(data);
    let take = || open(store, &Git, data, &programs, &claude, &task.key, false);

    let mut opened = take().await.unwrap();
    assert_eq!(opened.task.status, TaskStatus::WithYou);
    let folder = opened.folder.clone();
    let args: Vec<_> = opened.command.get_args().map(|a| a.to_owned()).collect();
    assert!(args.iter().any(|a| a == "--settings"), "it is guarded");
    let mut session = opened.command.spawn().unwrap();
    opened.runs(store, session.id()).await.unwrap();
    write(&folder, "invoice.txt", "total, rate by hand\n");
    write(&folder, ".gitignore", "*.local\n");
    write(&folder, ".env.local", "RATE=2\n");

    // Nobody else gets in, also after Lodestone was closed and opened, and its terminal was killed.
    let scheduler = Scheduler::new(store.clone());
    let back = || scheduler.give_back(&Git, data, &task.id);
    assert!(take().await.is_err());
    assert!(back().await.is_err());
    recover(store, &Git, data).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(folder.join("invoice.txt")).unwrap(),
        "total, rate by hand\n"
    );
    assert!(scheduler.retry(&task.id, "").await.is_err());
    assert!(scheduler.skip(&Git, data, &task.id).await.is_err());
    assert!(scheduler.accept(&Git, data, &task.id).await.is_err());
    drop(opened);
    assert!(back().await.is_err(), "the session still runs");
    assert!(take().await.is_err(), "the session still runs");
    session.kill().unwrap();
    session.wait().unwrap();

    let given = back().await.unwrap();
    assert_eq!(given.status, TaskStatus::Ready);
    let kept = store.list_checkpoints(&task.id).await.unwrap();
    assert_eq!(kept.len(), 2, "before and after");
    let what = format!("{}:invoice.txt", kept[1].commit_sha);
    assert_eq!(git(&folder, &["show", &what]), "total, rate by hand");

    // What git ignores is in no commit, so it is moved to a safe place, and the task says where.
    assert!(!folder.join(".env.local").exists());
    let reason = given.status_reason.unwrap();
    let place = reason
        .split(" are in ")
        .nth(1)
        .unwrap()
        .trim_end_matches(" now.");
    let own = std::path::Path::new(place).join(".env.local");
    assert_eq!(std::fs::read_to_string(own).unwrap(), "RATE=2\n");
    std::fs::remove_file(folder.join(".gitignore")).unwrap();

    // Lodestone is killed while it checks this, and the work is still what is checked next.
    for to in [TaskStatus::InProgress, TaskStatus::Verifying] {
        store.set_task_status(&task.id, to, None).await.unwrap();
    }
    recover(store, &Git, data).await.unwrap();
    assert!(folder.join("invoice.txt").exists());

    // Only its checks and the review are left: no session works on it.
    let runner = FakeRunner::new([review(true, "Yes.")]);
    let tasks = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    scheduler
        .start(tasks, &setup.project.id, |_| {})
        .await
        .unwrap();
    assert!(scheduler.wait(&setup.project.id, LIMIT).await);
    let done = store.get_task(&task.id).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    let project = store.get_project(&setup.project.id).await.unwrap();
    assert_eq!(project.status, ProjectStatus::Completed);
    let what = format!("{}:invoice.txt", done.commit_sha.unwrap());
    assert_eq!(git(setup.root(), &["show", &what]), "total, rate by hand");
}

#[tokio::test]
async fn work_that_was_given_back_outlives_a_time_in_which_the_task_has_to_wait() {
    let setup = Setup::new().await;
    let (store, data) = (&setup.store, setup.dir.path());
    store.trust_project(&setup.project.id).await.unwrap();
    let first = setup.task().await;
    let new = NewTask {
        project_id: setup.project.id.clone(),
        title: "Use the rate".into(),
        depends_on: vec![first.id.clone()],
        ..Default::default()
    };
    let task = store.create_task(&new).await.unwrap();
    // It was ready when the user took it. What it waits for came later.
    let ready = TaskStatus::Ready;
    store.set_task_status(&task.id, ready, None).await.unwrap();
    let (programs, claude) = programs(data);
    let opened = open(store, &Git, data, &programs, &claude, &task.key, false);
    let folder = opened.await.unwrap().folder.clone();
    write(&folder, "invoice.txt", "total, by hand\n");

    let scheduler = Scheduler::new(store.clone());
    let given = scheduler.give_back(&Git, data, &task.id).await.unwrap();
    assert_eq!(given.status, TaskStatus::Todo);
    let why = given.status_reason.expect("it says that its work is there");
    recover(store, &Git, data).await.unwrap();
    assert!(folder.join("invoice.txt").exists());

    scheduler.skip(&Git, data, &first.id).await.unwrap();
    let now = store.get_task(&task.id).await.unwrap();
    assert_eq!(now.status, TaskStatus::Ready);
    assert_eq!(now.status_reason, Some(why));
}
