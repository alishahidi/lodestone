//! What the user decides about the finished work of a change set. Claude Code is faked, git is real.
#![cfg(unix)]

mod common;

use std::path::Path;

use common::changes::{does, Three};
use common::git;
use lodestone_domain::{MessageState, Project, ReviewedWork, TaskStatus, WorkVerdict};
use lodestone_git::Git;
use lodestone_runner::fake::FakeRunner;

/// All three tasks are done, and each has a commit.
async fn finished() -> Three {
    let t = Three::new().await;
    let runner = FakeRunner::answering(does(&Default::default()));
    t.start(&runner).await.expect("it starts");
    for project in [&t.lib, &t.billing, &t.web] {
        t.ended(project).await;
    }
    checked(&t).await;
    t
}

/// Waits until nobody checks the projects together.
async fn checked(t: &Three) {
    for _ in 0..1_000 {
        let report = t.store().get_together(&t.change.id).await;
        let is_there = report.expect("the report can be read").is_some();
        if is_there && !t.scheduler.checks_together(&t.change.id).await {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the projects were not checked together");
}

async fn work_in(t: &Three, project: &Project) -> ReviewedWork {
    let commit = t.task_in(project).await.commit_sha;
    ReviewedWork {
        project_id: project.id.clone(),
        commit: commit.expect("it has a commit"),
    }
}

async fn verdicts(t: &Three) -> Vec<Option<WorkVerdict>> {
    let change = t.store().get_change_set(&t.change.id).await;
    let parts = change.expect("it is there").parts;
    parts.into_iter().map(|p| p.verdict).collect()
}

fn tip(project: &Project, branch: &str) -> String {
    let tip = git(Path::new(&project.root_path), &["rev-parse", branch]);
    tip.trim().to_owned()
}

#[tokio::test]
async fn work_is_approved_alone_or_all_at_once_and_only_as_it_was_seen() {
    use WorkVerdict::{Approved, Waiting};
    let t = finished().await;
    let id = &t.change.id;
    assert_eq!(verdicts(&t).await, [Some(Waiting); 3]);

    let (lib, billing) = (work_in(&t, &t.lib).await, work_in(&t, &t.billing).await);
    let old = ReviewedWork {
        commit: "0".repeat(40),
        ..work_in(&t, &t.web).await
    };
    let refused = t.store().approve_work(id, &[lib.clone(), old]).await;
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("changed since you looked at it"), "{why}");
    assert_eq!(verdicts(&t).await, [Some(Waiting); 3], "all or nothing");
    assert!(t.store().approve_work(id, &[]).await.is_err());

    t.store().approve_work(id, &[lib]).await.unwrap();
    let expected = [Approved, Waiting, Waiting].map(Some);
    assert_eq!(verdicts(&t).await, expected);
    let rest = [billing, work_in(&t, &t.web).await];
    t.store().approve_work(id, &rest).await.unwrap();
    assert_eq!(verdicts(&t).await, [Some(Approved); 3]);
    // It is a decision, and no merge.
    assert_ne!(tip(&t.lib, "main"), tip(&t.lib, &t.branch().await));
}

#[tokio::test]
async fn one_project_is_rolled_back_and_brought_back_alone() {
    use WorkVerdict::{Approved, RolledBack, Waiting};
    let t = finished().await;
    let (id, branch) = (&t.change.id, t.branch().await);
    let (lib, web) = (work_in(&t, &t.lib).await, work_in(&t, &t.web).await);
    let task = t.task_in(&t.web).await;
    t.store()
        .approve_work(id, &[lib, web.clone()])
        .await
        .unwrap();

    let back = t.scheduler.roll_back(&Git, id, &web).await.unwrap();
    assert_eq!(back.status, TaskStatus::Skipped);
    let why = back.status_reason.unwrap();
    assert!(why.contains(&web.commit[..7]), "{why}");
    let expected = [Approved, Waiting, RolledBack].map(Some);
    assert_eq!(verdicts(&t).await, expected);
    assert_eq!(tip(&t.web, &branch), tip(&t.web, "main"));
    assert_ne!(tip(&t.lib, &branch), tip(&t.lib, "main"));
    let kept = format!("refs/lodestone/left/{}/{}", task.id, web.commit);
    assert_eq!(tip(&t.web, &kept), web.commit);
    // Not twice, and the drawer of the task does not offer a way around the review.
    assert!(t.scheduler.roll_back(&Git, id, &web).await.is_err());
    let folder = t.setup.dir.path();
    assert!(t.scheduler.accept(&Git, folder, &task.id).await.is_err());

    let again = t.scheduler.bring_back(&Git, id, &t.web.id).await.unwrap();
    assert_eq!(again.status, TaskStatus::Done);
    assert_eq!(again.status_reason, task.status_reason);
    assert_eq!(tip(&t.web, &branch), web.commit);
    // The user looks at it once more.
    let expected = [Approved, Waiting, Waiting].map(Some);
    assert_eq!(verdicts(&t).await, expected);
    assert!(t.scheduler.skip(&Git, folder, &task.id).await.is_err());
    assert!(t.scheduler.bring_back(&Git, id, &t.web.id).await.is_err());
}

#[tokio::test]
async fn nothing_is_rolled_back_that_would_lose_work_or_is_somewhere_else() {
    let t = finished().await;
    let (id, branch) = (&t.change.id, t.branch().await);
    let refused = async |project: &Project| {
        let work = work_in(&t, project).await;
        let refused = t.scheduler.roll_back(&Git, id, &work).await;
        let task = t.task_in(project).await;
        assert_eq!(task.status, TaskStatus::Done);
        refused.unwrap_err().to_string()
    };
    let run = |project: &Project, args: &[&str]| git(Path::new(&project.root_path), args);

    // The user merged it already.
    run(&t.lib, &["merge", "--quiet", &branch]);
    let why = refused(&t.lib).await;
    assert!(why.contains("on main already"), "{why}");
    // The user has the branch open.
    run(&t.billing, &["checkout", "--quiet", &branch]);
    let why = refused(&t.billing).await;
    assert!(why.contains("is checked out"), "{why}");
    // The user added something of their own.
    run(
        &t.billing,
        &["commit", "--quiet", "--allow-empty", "-m", "Own"],
    );
    run(&t.billing, &["checkout", "--quiet", "main"]);
    let own = tip(&t.billing, &branch);
    let why = refused(&t.billing).await;
    assert!(why.contains("Nothing was moved"), "{why}");
    assert_eq!(tip(&t.billing, &branch), own);
    // The user deleted the branch.
    run(&t.web, &["branch", "--quiet", "-D", &branch]);
    let why = refused(&t.web).await;
    assert!(why.contains("or deleted"), "{why}");
}

#[tokio::test]
async fn what_was_rolled_back_is_told_its_messages_again_and_tells_nobody_anything() {
    let t = finished().await;
    let (lib, web) = (t.task_in(&t.lib).await, t.task_in(&t.web).await);
    let store = t.store();
    store
        .leave_message(&lib.id, &t.web.id, "It is renamed.")
        .await
        .unwrap();
    let state = async || store.messages_for(&t.web.id).await.unwrap()[0].state;
    let message = store.messages_for(&t.web.id).await.unwrap()[0].id.clone();
    store.messages_told(&[message], &web.id).await.unwrap();
    assert_eq!(state().await, MessageState::Read);

    let id = &t.change.id;
    let work = work_in(&t, &t.web).await;
    t.scheduler.roll_back(&Git, id, &work).await.unwrap();
    assert_eq!(state().await, MessageState::Waiting);
    let work = work_in(&t, &t.lib).await;
    t.scheduler.roll_back(&Git, id, &work).await.unwrap();
    assert_eq!(state().await, MessageState::Dismissed);
    t.scheduler.bring_back(&Git, id, &t.lib.id).await.unwrap();
    assert_eq!(state().await, MessageState::Waiting);
}
