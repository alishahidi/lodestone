//! Tasks that begin with what is in the user's own folder, and whose finished work comes back there without a commit.
#![cfg(unix)]

mod common;

use std::path::Path;

use common::{git, review, works, write, Setup, LIMIT};
use lodestone_domain::{BranchChoice, Finish, Task, TaskStatus, TaskWay};
use lodestone_git::Git;
use lodestone_orchestrator::recover::recover;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::fake::FakeRunner;

const BRANCH: &str = "feat/rates";

/// The user is on a branch, with an edit and a new file that are not committed.
async fn setup() -> Setup {
    let setup = Setup::new().await;
    let id = &setup.project.id;
    setup
        .store
        .trust_project(id)
        .await
        .expect("the test can be set up");
    let root = setup.root();
    git(root, &["switch", "--quiet", "-c", BRANCH]);
    write(root, "check.sh", "test ! -e broken\n");
    write(root, "note.txt", "mine\n");
    setup
}

async fn request(setup: &Setup, words: &str) -> Task {
    let choice = BranchChoice {
        name: BRANCH.into(),
        base: "main".into(),
        finish: Finish::Keep,
        is_new: false,
    };
    let (store, id) = (&setup.store, &setup.project.id);
    let made = store.add_request_on(id, words, TaskWay::Normal, Some(&choice));
    made.await.expect("the test can be set up")
}

async fn run(setup: &Setup, runner: &FakeRunner, task: &Task) -> Task {
    let tasks = TaskLoop::new(setup.planner(runner), Git).with_limit(LIMIT);
    let done = tasks.run(&task.id, &Stop::default(), |_| {}).await;
    done.expect("the test can be set up")
}

fn read(setup: &Setup, file: &str) -> String {
    std::fs::read_to_string(setup.root().join(file)).unwrap_or_default()
}

fn status(setup: &Setup) -> String {
    git(setup.root(), &["status", "--porcelain"])
}

fn adds(file: &'static str) -> impl Fn(&Path) + Send + Sync + 'static {
    move |folder| {
        assert_eq!(
            std::fs::read_to_string(folder.join("note.txt")).expect("the test can be set up"),
            "mine\n"
        );
        write(folder, file, "new\n");
    }
}

#[tokio::test]
async fn finished_work_is_in_the_folder_and_nothing_is_committed() {
    let setup = setup().await;
    let head = git(setup.root(), &["rev-parse", "HEAD"]);
    let task = request(&setup, "Add a rate").await;
    let runner = FakeRunner::new([works(adds("rate.txt")), review(true, "Yes.")]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    assert_eq!(read(&setup, "rate.txt"), "new\n");
    assert_eq!(git(setup.root(), &["rev-parse", "HEAD"]), head);
    assert_eq!(
        git(setup.root(), &["branch", "--format=%(refname:short)"]),
        "feat/rates\nmain"
    );

    // Taken out, only the user's own work is there. Then it comes back.
    let desk = Scheduler::new(setup.store.clone());
    let out = desk.take_out(&Git, &task.id).await.unwrap();
    assert_eq!(out.status, TaskStatus::Skipped);
    assert_eq!(status(&setup), "M check.sh\n?? note.txt");
    assert!(desk.take_out(&Git, &task.id).await.is_err());
    let back = desk.put_in_again(&Git, &task.id).await.unwrap();
    assert_eq!(back.status, TaskStatus::Done);
    assert_eq!(read(&setup, "rate.txt"), "new\n");
}

#[tokio::test]
async fn an_open_edit_of_the_user_is_not_held_against_the_task() {
    let setup = setup().await;
    let task = request(&setup, "Add a rate").await;
    let root = setup.root().to_owned();
    // The user breaks their own check while the work is reviewed.
    let reviewed = review(true, "Yes.").on_start(move |_| write(&root, "broken", "half an edit\n"));
    let runner = FakeRunner::new([works(adds("rate.txt")), reviewed]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    assert_eq!(runner.specs().len(), 2, "not checked again");
    assert_eq!(read(&setup, "broken"), "half an edit\n");
    assert_eq!(read(&setup, "rate.txt"), "new\n");
}

#[tokio::test]
async fn work_that_does_not_fit_or_has_no_place_waits_for_the_user() {
    let setup = setup().await;
    let task = request(&setup, "Name the rate").await;
    let root = setup.root().to_owned();
    let reviewed = review(true, "Yes.").on_start(move |_| write(&root, "invoice.txt", "sum\n"));
    let change = works(|folder| write(folder, "invoice.txt", "total, rate\n"));
    let ended = run(&setup, &FakeRunner::new([change, reviewed]), &task).await;
    assert_eq!(ended.status, TaskStatus::NeedsHuman);
    let why = ended.status_reason.unwrap();
    assert!(why.contains("same lines of invoice.txt"), "{why}");
    assert_eq!(read(&setup, "invoice.txt"), "sum\n");

    // The user goes to another branch meanwhile. The work waits, and comes when they are back.
    let task = request(&setup, "Add a rate").await;
    let root = setup.root().to_owned();
    let reviewed = review(true, "Yes.").on_start(move |_| {
        git(&root, &["switch", "--quiet", "-c", "other"]);
    });
    let runner = FakeRunner::new([works(adds("rate.txt")), reviewed]);
    let ended = run(&setup, &runner, &task).await;
    assert_eq!(ended.status, TaskStatus::NeedsHuman);
    let why = ended.status_reason.unwrap();
    assert!(why.contains("Switch back to feat/rates"), "{why}");
    assert_eq!(read(&setup, "rate.txt"), "");
    let desk = Scheduler::new(setup.store.clone());
    assert!(desk.accept(&Git, setup.dir.path(), &task.id).await.is_err());
    git(setup.root(), &["switch", "--quiet", BRANCH]);
    let done = desk.accept(&Git, setup.dir.path(), &task.id).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(read(&setup, "rate.txt"), "new\n");
}

#[tokio::test]
async fn work_that_waited_comes_by_itself_and_only_as_it_was_checked() {
    let setup = setup().await;
    let (dir, id) = (setup.dir.path(), &setup.project.id);
    let desk = Scheduler::new(setup.store.clone());
    let waits = async |words: &str, file: &'static str| {
        let task = request(&setup, words).await;
        let root = setup.root().to_owned();
        let away = review(true, "Yes.").on_start(move |_| {
            git(&root, &["switch", "--quiet", "main"]);
        });
        let runner = FakeRunner::new([works(adds(file)), away]);
        let task = run(&setup, &runner, &task).await;
        assert_eq!(task.status, TaskStatus::NeedsHuman);
        assert!(desk.land_waiting(&Git, dir, id).await.unwrap().is_empty());
        assert_eq!(read(&setup, file), "");
        git(setup.root(), &["switch", "--quiet", BRANCH]);
        task
    };
    let task = waits("Add a rate", "rate.txt").await;
    // The user went on in their folder too.
    write(setup.root(), "later.txt", "mine\n");
    let done = desk.land_waiting(&Git, dir, id).await.unwrap();
    assert_eq!((done.len(), &done[0].id), (1, &task.id));
    assert_eq!(read(&setup, "rate.txt"), "new\n");
    assert_eq!(read(&setup, "later.txt"), "mine\n");

    // Somebody changed the work after the checks. Then the user decides.
    let task = waits("Add a sum", "sum.txt").await;
    let own = dir.join("worktrees").join(id).join(&task.id);
    write(&own, "sum.txt", "by hand\n");
    assert!(desk.land_waiting(&Git, dir, id).await.unwrap().is_empty());
    assert_eq!(read(&setup, "sum.txt"), "");
    assert_eq!(
        std::fs::read_to_string(own.join("sum.txt")).unwrap(),
        "by hand\n"
    );
}

#[tokio::test]
async fn work_that_nobody_checked_waits_too_and_does_not_say_that_it_was_checked() {
    let setup = setup().await;
    let (dir, id) = (setup.dir.path(), &setup.project.id);
    let task = setup.store.add_request(id, "Add a rate", TaskWay::Quick);
    let task = task.await.unwrap();
    let root = setup.root().to_owned();
    let away = works(move |folder| {
        write(folder, "rate.txt", "new\n");
        git(&root, &["switch", "--quiet", "main"]);
    });
    let task = run(&setup, &FakeRunner::new([away]), &task).await;
    let why = task.status_reason.unwrap();
    assert_eq!(task.status, TaskStatus::NeedsHuman, "{why}");
    assert!(
        why.starts_with("The work is done, without checks."),
        "{why}"
    );

    git(setup.root(), &["switch", "--quiet", BRANCH]);
    let desk = Scheduler::new(setup.store.clone());
    let done = desk.land_waiting(&Git, dir, id).await.unwrap();
    assert_eq!(done.len(), 1);
    let why = done[0].status_reason.as_deref().unwrap();
    assert!(!why.contains("check"), "{why}");
    assert_eq!(read(&setup, "rate.txt"), "new\n");
}

#[tokio::test]
async fn a_question_is_answered_and_changes_nothing() {
    let setup = setup().await;
    let before = status(&setup);
    write(setup.root(), ".env", "KEY=1\n");
    let store = &setup.store;
    let task = store.add_request(&setup.project.id, "Why is it slow?", TaskWay::Answer);
    let task = task.await.unwrap();
    let answer = serde_json::json!({"text": "It reads the file twice.", "summary": "Twice."});
    let answer =
        serde_json::json!({"subtype": "success", "is_error": false, "structured_output": answer});
    let answer = common::ends_with(answer).on_start(|spec| {
        // It sees what is not committed, and nothing that may hold a secret.
        assert!(spec.cwd.join("note.txt").exists() && !spec.cwd.join(".env").exists());
    });
    let runner = FakeRunner::new([answer]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    assert_eq!(done.summary.as_deref(), Some("Twice."));
    let kept = store.research_note(&task.id).await.unwrap().unwrap();
    assert_eq!(kept.text, "It reads the file twice.");
    assert_eq!(
        status(&setup),
        format!("{before}\n?? .env").replace("?? note.txt\n?? .env", "?? .env\n?? note.txt")
    );
    let spec = &runner.specs()[0];
    assert!(!spec
        .tools
        .iter()
        .any(|t| ["Edit", "Write", "Bash"].contains(&t.as_str())));
    assert!(spec.prompt.contains("+mine") && !spec.prompt.contains("KEY=1"));
}

#[tokio::test]
async fn a_landing_that_was_killed_is_finished_at_the_next_start() {
    let setup = setup().await;
    let task = request(&setup, "Add a rate").await;
    let runner = FakeRunner::new([works(adds("rate.txt")), review(true, "Yes.")]);
    let done = run(&setup, &runner, &task).await;
    let commit = done.commit_sha.unwrap();
    // As it was in the middle: noted, but the file is not there yet.
    let (store, root) = (&setup.store, setup.root());
    for to in [
        TaskStatus::Todo,
        TaskStatus::Ready,
        TaskStatus::InProgress,
        TaskStatus::Verifying,
    ] {
        store.set_task_status(&task.id, to, None).await.unwrap();
    }
    let result = store.set_task_result(&task.id, Some("Added."), Some(&commit));
    result.await.unwrap();
    git(
        root,
        &[
            "update-ref",
            "-d",
            &format!("refs/lodestone/landed/{}", task.id),
        ],
    );
    git(
        root,
        &[
            "update-ref",
            &format!("refs/lodestone/landing/{}", task.id),
            &commit,
        ],
    );
    std::fs::remove_file(root.join("rate.txt")).unwrap();
    recover(store, &Git, setup.dir.path()).await.unwrap();
    let task = store.get_task(&task.id).await.unwrap();
    assert_eq!(task.status, TaskStatus::Done);
    assert_eq!(read(&setup, "rate.txt"), "new\n");
}

/// While the review runs, the user types the same change as the task, and goes on with other work.
#[tokio::test]
async fn taking_out_a_task_whose_change_the_user_made_too_keeps_the_users_work() {
    let setup = setup().await;
    let task = request(&setup, "Add a rate").await;
    let root = setup.root().to_owned();
    let reviewed = review(true, "Yes.").on_start(move |_| {
        write(&root, "rate.txt", "new\n");
        write(&root, "hours.txt", "hours of my own work\n");
    });
    let runner = FakeRunner::new([works(adds("rate.txt")), reviewed]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    let desk = Scheduler::new(setup.store.clone());
    let out = desk.take_out(&Git, &task.id).await;
    let out = out.map(|t| t.status);
    assert_eq!(
        (
            read(&setup, "hours.txt").as_str(),
            read(&setup, "note.txt").as_str()
        ),
        ("hours of my own work\n", "mine\n"),
        "{out:?}\n{}",
        status(&setup)
    );
}
