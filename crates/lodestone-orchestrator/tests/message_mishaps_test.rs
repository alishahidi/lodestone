//! From the review of phase 13: messages between projects when the work does not go straight on.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::session::Work;
use common::{review, works, write, Setup, LIMIT};
use lodestone_domain::{GoBack, LinkDraft, LinkKind, MessageState, Project, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::fake::FakeRunner;
use lodestone_store::{NewProject, NewTask};

const RENAMED: &str = "amount became amountMinor.";

async fn linked(setup: &Setup, name: &str) -> Project {
    let new = NewProject {
        workspace_id: setup.project.workspace_id.clone(),
        name: name.into(),
        root_path: setup.dir.path().join(name).display().to_string(),
        stack_hint: String::new(),
        settings: Default::default(),
    };
    let project = setup
        .store
        .create_project(&new)
        .await
        .expect("the test can be set up");
    let link = LinkDraft {
        from_id: setup.project.id.clone(),
        to_id: project.id.clone(),
        kind: LinkKind::Api,
        title: "Invoices".into(),
        note: String::new(),
        task_ids: Vec::new(),
    };
    setup
        .store
        .create_link(link)
        .await
        .expect("the test can be set up");
    project
}

async fn states(setup: &Setup, project: &Project) -> Vec<MessageState> {
    let all = setup
        .store
        .messages_for(&project.id)
        .await
        .expect("the test can be set up");
    all.iter().map(|m| m.state).collect()
}

/// A task of `from` that is done and told the first project something.
async fn told_by(setup: &Setup, from: &Project, text: &str) -> Task {
    use TaskStatus::{Done, InProgress, Ready, Verifying};
    let new = NewTask {
        project_id: from.id.clone(),
        title: "Count money in minor units".into(),
        ..Default::default()
    };
    let store = &setup.store;
    let task = store
        .create_task(&new)
        .await
        .expect("the test can be set up");
    let left = store.leave_message(&task.id, &setup.project.id, text).await;
    left.expect("the test can be set up");
    for to in [Ready, InProgress, Verifying, Done] {
        store
            .set_task_status(&task.id, to, None)
            .await
            .expect("the test can be set up");
    }
    task
}

const TWO_STEPS: &str = r#"
tool one Edit; echo "total, rate" > invoice.txt; result one
wait_for one
tool two Bash; mkdir -p src; echo two > src/two.txt; result two
wait_for two
"#;
const FINISHES: &str = r#"tool three Edit; mkdir -p src; echo three > src/three.txt; result three"#;

/// A session that made two steps and then told web-app something.
async fn after_two_steps() -> (Work, Project) {
    let work = Work::new(TWO_STEPS).await;
    let web = linked(&work.setup, "web-app").await;
    work.start().await;
    work.is_at("one").await;
    work.has(2).await;
    work.go("one");
    work.is_at("two").await;
    work.has(3).await;
    tokio::time::sleep(Duration::from_millis(5)).await;
    let store = &work.setup.store;
    let left = store.leave_message(&work.task.id, &web.id, RENAMED).await;
    left.expect("the test can be set up");
    (work, web)
}

/// Puts the files back, and lets the same session go on.
async fn back(work: &Work, checkpoint: &str) {
    let (dir, id) = (work.setup.dir.path(), &work.task.id);
    let files = GoBack::Files;
    let gone = work
        .scheduler
        .go_back(&Git, dir, id, checkpoint, files, None);
    gone.await.expect("the test can be set up");
}

#[tokio::test]
async fn going_forward_again_brings_the_message_back_with_the_files() {
    let (work, web) = after_two_steps().await;
    let seen = work.seen().await;
    back(&work, &seen[0].id).await;
    assert!(!work.folder().join("src/two.txt").exists());
    let all = work.seen().await;
    back(&work, &all[3].id).await;
    assert!(work.folder().join("src/two.txt").exists());
    assert_eq!(states(&work.setup, &web).await, [MessageState::Held]);
}

#[tokio::test]
async fn a_session_that_goes_on_after_going_back_knows_that_its_message_is_gone() {
    let (work, web) = after_two_steps().await;
    let seen = work.seen().await;
    // The last step made the change that the message is about: only the files after it are gone.
    back(&work, &seen[2].id).await;
    work.ended().await;
    work.plays(FINISHES);
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let (args, told) = work.asked(2);
    assert!(args.contains("--resume s"), "the same session: {args}");
    let is_kept = !states(&work.setup, &web).await.is_empty();
    assert!(
        is_kept || told.contains("web-app"),
        "the message is gone and the session was told only: {told}"
    );
}

#[tokio::test]
async fn the_next_attempt_knows_what_the_refused_one_told_a_linked_project() {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.unwrap();
    let web = linked(&setup, "web-app").await;
    let task = setup.task().await;
    // The first attempt renames a field and tells web-app. It is refused, and the second one does it
    // without the new name.
    let (store, from, to) = (setup.store.clone(), task.id.clone(), web.id.clone());
    let first = works(move |p| {
        write(p, "invoice.txt", "total, amountMinor\n");
        let (store, from, to) = (store.clone(), from.clone(), to.clone());
        let tell = std::thread::spawn(move || {
            let wait = tokio::runtime::Runtime::new().unwrap();
            wait.block_on(store.leave_message(&from, &to, RENAMED))
                .unwrap();
        });
        tell.join().unwrap();
    });
    let second = works(|p| write(p, "invoice.txt", "total, rate\n"));
    let no = review(false, "The name amount must stay.");
    let runner = FakeRunner::new([first, no, second, review(true, "Yes.")]);
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    let done = all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    let asked = &runner.specs()[2].prompt;
    let is_told = states(&setup, &web).await == [MessageState::Waiting];
    assert!(
        !is_told || asked.contains(RENAMED),
        "web-app is told \"{RENAMED}\", which is not true, and the second attempt never heard of it"
    );
}

#[tokio::test]
async fn a_message_that_no_session_has_read_still_waits() {
    let steps = format!(
        "{}\nuntil_paused\n",
        r#"tool one Edit; echo "total, rate" > invoice.txt; result one"#
    );
    let work = Work::new(&steps).await;
    let setup = &work.setup;
    let web = linked(setup, "web-app").await;
    work.start().await;
    work.has(2).await;
    let (tasks, id) = (&work.scheduler, work.task.id.as_str());
    tasks.pause_task(id).await.unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::Paused);

    told_by(setup, &web, RENAMED).await;
    let all = setup.store.messages_for(&setup.project.id).await.unwrap();
    tasks.pass_on(&all[0].id, id).await.unwrap();
    // The user stops the task instead, and takes its work as it is.
    tasks.cancel_task(id, "Enough.").await.unwrap();
    let done = tasks.accept(&Git, setup.dir.path(), id).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    let said = setup.store.list_messages(id).await.unwrap();
    assert_eq!(said[0].heard_at, None, "no session has read it");
    assert_eq!(states(setup, &setup.project).await, [MessageState::Waiting]);
}

#[tokio::test]
async fn messages_without_room_wait_for_the_task_after_the_next() {
    let work = Work::new(r#"tool one Edit; echo "total, rate" >> invoice.txt; result one"#).await;
    let setup = &work.setup;
    let web = linked(setup, "web-app").await;
    for n in 0..7 {
        told_by(setup, &web, &format!("{n}{}", "x".repeat(990))).await;
    }
    work.start().await;
    work.ended().await;
    let states = states(setup, &setup.project).await;
    let read = states.iter().filter(|s| **s == MessageState::Read).count();
    assert_eq!((read, states[6]), (5, MessageState::Waiting));
}

#[tokio::test]
async fn the_review_knows_every_message_that_the_task_was_told() {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.unwrap();
    let web = linked(&setup, "web-app").await;
    // The next task has no room for so many, but the user can pass on more of them.
    for n in 0..8 {
        let text = format!("message {n} {}", "x".repeat(900));
        told_by(&setup, &web, &text).await;
    }
    let task = setup.task().await;
    let all = setup.store.messages_for(&setup.project.id).await.unwrap();
    let ids: Vec<_> = all.into_iter().map(|m| m.id).collect();
    let told = setup.store.messages_told(&ids, &task.id).await;
    told.unwrap();
    let change = works(|p| write(p, "invoice.txt", "total, amountMinor\n"));
    let runner = FakeRunner::new([change, review(true, "Yes.")]);
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    let asked = &runner.specs()[1].prompt;
    for n in 0..8 {
        assert!(asked.contains(&format!("message {n} ")), "{n}: {asked}");
    }
}
