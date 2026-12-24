//! What the user hears about while they do something else, from a real database.
#![cfg(unix)]

mod common;

use std::sync::Arc;

use common::changes::{does, Three};
use common::{review, Setup};
use lodestone_domain::{Project, ProjectStatus, RunKind, TaskStatus};
use lodestone_orchestrator::news::{news, Happened, News};
use lodestone_runner::fake::FakeRunner;
use lodestone_store::{NewPermission, NewRun, Store};

async fn all(store: &Store) -> Vec<News> {
    news(store).await.expect("it can be read")
}

async fn set(store: &Store, project: &Project, to: ProjectStatus, why: Option<&str>) {
    let set = store.set_project_status(&project.id, to, why).await;
    set.expect("the status can change");
}

#[tokio::test]
async fn a_task_needs_the_user_until_they_decide() {
    let s = Setup::new().await;
    let (store, task) = (&s.store, s.task().await);
    assert_eq!(all(store).await, []);
    let set = |to, why| store.set_task_status(&task.id, to, why);
    set(TaskStatus::Ready, None).await.unwrap();
    set(TaskStatus::InProgress, None).await.unwrap();
    set(TaskStatus::Failed, Some("No.")).await.unwrap();
    assert_eq!(all(store).await, [], "it is tried again by itself");
    set(TaskStatus::NeedsHuman, Some("No.")).await.unwrap();
    let first = all(store).await;
    assert_eq!(first.len(), 1);
    let expected = Happened::NeedsYou {
        project_id: s.project.id.clone(),
        task_id: task.id.clone(),
        key: task.key.clone(),
    };
    assert_eq!(first[0].what, expected);
    assert_eq!(first[0].workspace_id, s.project.workspace_id);
    assert_eq!(all(store).await, first);

    set(TaskStatus::Ready, None).await.unwrap();
    assert_eq!(all(store).await, []);
    set(TaskStatus::InProgress, None).await.unwrap();
    set(TaskStatus::NeedsHuman, Some("You cancelled it: not now"))
        .await
        .unwrap();
    assert_eq!(all(store).await, [], "the user did that");
    set(TaskStatus::Ready, None).await.unwrap();
    set(TaskStatus::InProgress, None).await.unwrap();
    set(TaskStatus::NeedsHuman, Some("No.")).await.unwrap();
    let again = all(store).await;
    assert_ne!(again[0].id, first[0].id);
}

#[tokio::test]
async fn a_question_of_a_session_needs_the_user() {
    let s = Setup::new().await;
    let task = s.task().await;
    let run = NewRun {
        project_id: s.project.id.clone(),
        task_id: Some(task.id.clone()),
        kind: RunKind::Execute,
        model: "sonnet".into(),
        log_path: None,
        packet: None,
    };
    let run = s.store.create_run(&run).await.unwrap();
    let ask = NewPermission {
        run_id: run.id,
        tool: "Bash".into(),
        what: "docker ps".into(),
        why: "It would work outside this folder.".into(),
        wait_ms: 60_000,
    };
    let ask = s.store.ask_permission(&ask).await.unwrap();
    let found = all(&s.store).await;
    assert_eq!(found.len(), 1);
    assert!(found[0].id.contains(&ask));
    assert!(matches!(&found[0].what, Happened::NeedsYou { key, .. } if *key == task.key));
}

#[tokio::test]
async fn a_project_that_pauses_by_itself_is_a_stop_and_its_end_is_news() {
    let s = Setup::new().await;
    let (store, p) = (&s.store, &s.project);
    use ProjectStatus::{Completed, Paused, Running};
    set(store, p, Running, None).await;
    set(store, p, Paused, None).await;
    assert_eq!(all(store).await, [], "the user paused it");
    set(store, p, Running, None).await;
    set(store, p, Paused, Some("Claude Code was not found.")).await;
    let project_id = p.id.clone();
    let stopped = all(store).await;
    assert_eq!(stopped.len(), 1);
    assert_eq!(stopped[0].what, Happened::Stopped { project_id });
    set(store, p, Running, None).await;
    set(store, p, Completed, None).await;
    let finished = all(store).await;
    assert_eq!(finished.len(), 1);
    let project_id = p.id.clone();
    assert_eq!(finished[0].what, Happened::Finished { project_id });
    assert_ne!(finished[0].id, stopped[0].id);
}

#[tokio::test]
async fn a_request_for_several_projects_is_finished_once() {
    let t = Three::new().await;
    let store = t.store();
    store.start_change_set(&t.change.id).await.unwrap();
    let projects = [&t.lib, &t.billing, &t.web];
    for (n, project) in projects.into_iter().enumerate() {
        assert_eq!(all(store).await, [], "{n} of 3 projects are done");
        let task = t.task_in(project).await;
        set(store, project, ProjectStatus::Running, None).await;
        let skipped = TaskStatus::Skipped;
        store
            .set_task_status(&task.id, skipped, None)
            .await
            .unwrap();
        set(store, project, ProjectStatus::Completed, None).await;
    }
    let found = all(store).await;
    assert_eq!(found.len(), 1, "{found:?}");
    let change_id = t.change.id.clone();
    assert_eq!(found[0].what, Happened::ChangeFinished { change_id });
}

/// The reasons that the scheduler really gives.
#[tokio::test]
async fn a_project_that_waits_for_a_decision_is_told_by_its_task_only() {
    let t = Three::new().await;
    let good = does(&Arc::default());
    let lib = t.lib.clone();
    let refuses = FakeRunner::answering(move |spec| {
        if spec.json_schema.is_some() && common::changes::is_in(&spec.cwd, &lib) {
            return review(false, "No.");
        }
        good(spec)
    });
    t.start(&refuses).await.unwrap();
    assert_eq!(t.ended(&t.lib).await.status, ProjectStatus::Paused);
    let found = all(t.store()).await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(found[0].what, Happened::NeedsYou { .. }));
    // Everything ends before the test does.
    t.scheduler
        .shut_down(std::time::Duration::from_secs(20))
        .await;
    let found = all(t.store()).await;
    assert_eq!(found.len(), 1, "closing Lodestone is no news: {found:?}");
}
