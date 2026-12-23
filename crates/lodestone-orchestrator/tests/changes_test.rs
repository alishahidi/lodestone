//! The tasks of a change set, worked on together: in the order of the links, and only they. Claude Code is faked, git and
//! the projects' commands are real.
#![cfg(unix)]

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::changes::{does, is_in, Three};
use common::{git, review};
use lodestone_domain::{ProjectStatus, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::run::TaskError;
use lodestone_runner::fake::FakeRunner;
use lodestone_store::NewTask;

fn order() -> Arc<Mutex<Vec<String>>> {
    Arc::default()
}

#[tokio::test]
async fn the_projects_run_in_the_order_of_the_links() {
    let t = Three::new().await;
    let order = order();
    t.start(&FakeRunner::answering(does(&order))).await.unwrap();
    for project in [&t.lib, &t.billing, &t.web] {
        let project = t.ended(project).await;
        assert_eq!(project.status, ProjectStatus::Completed, "{project:?}");
        assert_eq!(project.status_reason, None);
    }
    let order = order.lock().unwrap().clone();
    assert_eq!(order.len(), 3);
    assert_eq!(order[0], t.lib.id);
    let branch = t.branch().await;
    for project in [&t.lib, &t.billing, &t.web] {
        let root = std::path::Path::new(&project.root_path);
        let text = git(root, &["show", &format!("{branch}:invoice.txt")]);
        assert_eq!(text, "totalMinor");
        assert_eq!(git(root, &["show", "main:invoice.txt"]), "total");
    }
    let again = t.start(&FakeRunner::answering(does(&Arc::default()))).await;
    assert!(matches!(again, Err(TaskError::NotReady(why)) if why.contains("nothing left")));
}

#[tokio::test]
async fn a_project_does_only_its_part_until_the_user_starts_all_of_it() {
    let t = Three::new().await;
    let own = NewTask {
        project_id: t.lib.id.clone(),
        title: "Something else".into(),
        scope_paths: vec!["docs/**".into()],
        acceptance_criteria: vec!["It is there".into()],
        ..Default::default()
    };
    let own = t.store().create_task(&own).await.unwrap();
    let runner = FakeRunner::answering(does(&order()));
    t.start(&runner).await.unwrap();
    let lib = t.ended(&t.lib).await;
    assert_eq!(lib.status, ProjectStatus::Paused);
    let reason = lib.status_reason.unwrap();
    assert!(reason.contains("wait until you start it"), "{reason}");
    let other = t.store().get_task(&own.id).await.unwrap();
    assert_eq!((other.status, other.attempts), (TaskStatus::Ready, 0));
    assert_eq!(t.task_in(&t.lib).await.status, TaskStatus::Done);
    t.ended(&t.web).await;
    t.ended(&t.billing).await;

    t.scheduler
        .start(t.tasks(&runner), &t.lib.id, |_| {})
        .await
        .unwrap();
    t.ended(&t.lib).await;
    let other = t.store().get_task(&own.id).await.unwrap();
    assert_ne!(other.attempts, 0, "now it is worked on");
}

#[tokio::test]
async fn the_others_wait_while_a_task_needs_a_person_and_then_go_on() {
    let t = Three::new().await;
    let lib = t.lib.clone();
    let good = does(&order());
    let refuses = FakeRunner::answering(move |spec| {
        if spec.json_schema.is_some() && is_in(&spec.cwd, &lib) {
            return review(false, "No.");
        }
        good(spec)
    });
    t.start(&refuses).await.unwrap();
    let paused = t.ended(&t.lib).await;
    let task = t.task_in(&t.lib).await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    assert_eq!(paused.status, ProjectStatus::Paused);
    for project in [&t.billing, &t.web] {
        let reason = t.waits(project).await;
        assert_eq!(reason, format!("Waits for {} in shared-lib.", task.key));
        assert_eq!(t.project(project).await.status, ProjectStatus::Running);
        assert_eq!(t.task_in(project).await.attempts, 0);
    }

    let data_dir = t.setup.dir.path();
    let done = t.scheduler.accept(&Git, data_dir, &task.id).await;
    assert_eq!(done.unwrap().status, TaskStatus::Done);
    for project in [&t.billing, &t.web] {
        assert_eq!(t.ended(project).await.status, ProjectStatus::Completed);
    }
}

#[tokio::test]
async fn a_retry_goes_on_with_the_part_and_wakes_the_others() {
    let t = Three::new().await;
    let own = NewTask {
        project_id: t.lib.id.clone(),
        title: "Something else".into(),
        ..Default::default()
    };
    let own = t.store().create_task(&own).await.unwrap();
    let refuses = FakeRunner::answering(|spec| match spec.json_schema {
        Some(_) => review(false, "No."),
        None => does(&Arc::default())(spec),
    });
    t.start(&refuses).await.unwrap();
    t.ended(&t.lib).await;
    let task = t.task_in(&t.lib).await;
    t.waits(&t.web).await;
    // Those that wait go on with what they were started with, so only this session is a new one.
    t.scheduler.retry(&task.id, "Again").await.unwrap();
    let good = FakeRunner::answering(does(&order()));
    let go_on = t
        .scheduler
        .go_on(t.tasks(&good), &t.lib.id, Some(&task.id), |_| {});
    go_on.await.unwrap();
    t.ended(&t.lib).await;
    assert_eq!(t.task_in(&t.lib).await.status, TaskStatus::Done);
    let other = t.store().get_task(&own.id).await.unwrap();
    assert_eq!(other.status, TaskStatus::Ready, "nobody asked for it");
    t.ended(&t.web).await;
    assert_ne!(t.task_in(&t.web).await.attempts, 0);
}

#[tokio::test]
async fn what_was_closed_or_paused_goes_on_when_it_is_started_again() {
    let t = Three::new().await;
    let slow = does(&order());
    let slow = FakeRunner::answering(move |spec| slow(spec).with_delay(Duration::from_secs(20)));
    t.start(&slow).await.unwrap();
    t.waits(&t.web).await;
    t.waits(&t.billing).await;
    assert_eq!(t.scheduler.at_work().await.unwrap(), 3);
    assert_eq!(t.scheduler.pause_all().await.unwrap(), 3);
    // Those that wait end at once.
    for project in [&t.billing, &t.web] {
        assert_eq!(t.ended(project).await.status, ProjectStatus::Paused);
    }
    t.scheduler.stop(&t.lib.id).await.unwrap();
    assert_eq!(t.ended(&t.lib).await.status, ProjectStatus::Paused);
    assert_ne!(t.task_in(&t.lib).await.status, TaskStatus::Done);

    t.start(&FakeRunner::answering(does(&order())))
        .await
        .unwrap();
    for project in [&t.lib, &t.billing, &t.web] {
        assert_eq!(t.ended(project).await.status, ProjectStatus::Completed);
    }
}

#[tokio::test]
async fn closing_lodestone_ends_those_that_wait() {
    let t = Three::new().await;
    let slow = does(&order());
    let slow = FakeRunner::answering(move |spec| slow(spec).with_delay(Duration::from_secs(20)));
    t.start(&slow).await.unwrap();
    t.waits(&t.web).await;
    assert!(t.scheduler.shut_down(Duration::from_secs(10)).await);
    let web = t.project(&t.web).await;
    assert_eq!(web.status, ProjectStatus::Paused);
    assert!(web.status_reason.unwrap().contains("closed"));
}

#[tokio::test]
async fn nothing_starts_before_every_project_is_trusted() {
    let t = Three::trusting(&["shared-lib", "billing-api"]).await;
    let runner = FakeRunner::answering(does(&order()));
    let refused = t.start(&runner).await;
    assert!(matches!(refused, Err(TaskError::NotTrusted)));
    for project in [&t.lib, &t.billing, &t.web] {
        assert_ne!(t.project(project).await.status, ProjectStatus::Running);
    }
    assert!(runner.specs().is_empty());
}

#[tokio::test]
async fn a_project_that_is_started_alone_does_not_wait_for_ever() {
    let t = Three::new().await;
    let runner = FakeRunner::answering(does(&order()));
    let start = t.scheduler.start(t.tasks(&runner), &t.web.id, |_| {});
    start.await.unwrap();
    let web = t.ended(&t.web).await;
    assert_eq!(web.status, ProjectStatus::Paused);
    let reason = web.status_reason.unwrap();
    assert!(reason.contains("tasks of other projects"), "{reason}");
}

#[tokio::test]
async fn nobody_waits_for_a_project_that_is_deleted() {
    let t = Three::new().await;
    let refuses = FakeRunner::answering(|spec| match spec.json_schema {
        Some(_) => review(false, "No."),
        None => does(&Arc::default())(spec),
    });
    t.start(&refuses).await.unwrap();
    t.ended(&t.lib).await;
    t.waits(&t.web).await;
    t.store().delete_project(&t.lib.id).await.unwrap();
    t.scheduler.look_again().await;
    t.ended(&t.web).await;
    assert_ne!(t.task_in(&t.web).await.attempts, 0, "it was worked on");
}
