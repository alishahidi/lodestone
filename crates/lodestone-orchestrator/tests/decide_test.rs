//! What a person decides about a task: to try it again with a word about it, to leave it out, or
//! that it is done. Claude Code is faked, git is real.
#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::{git, review, works, write, Setup, LIMIT};
use lodestone_domain::{MilestoneStatus, ProjectStatus, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::decide::patch_of;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::FakeRunner;
use lodestone_store::{NewMilestone, NewTask};

const BRANCH: &str = "lodestone/rates-7k2q";

struct Work {
    setup: Setup,
    scheduler: Scheduler,
    milestone: String,
}

impl Work {
    async fn new() -> Self {
        let setup = Setup::new().await;
        let id = &setup.project.id;
        setup
            .store
            .trust_project(id)
            .await
            .expect("the test can be set up");
        let new = NewMilestone {
            project_id: id.clone(),
            title: "Rates".into(),
            order: 1,
            branch: Some(BRANCH.into()),
            ..Default::default()
        };
        let milestone = setup
            .store
            .create_milestone(&new)
            .await
            .expect("the test can be set up")
            .id;
        let scheduler = Scheduler::new(setup.store.clone());
        Self {
            setup,
            scheduler,
            milestone,
        }
    }

    async fn task(&self, folder: &str, needs: &[&Task]) -> Task {
        let new = NewTask {
            project_id: self.setup.project.id.clone(),
            milestone_id: Some(self.milestone.clone()),
            title: format!("Change {folder}"),
            scope_paths: vec![format!("{folder}/**")],
            acceptance_criteria: vec!["The folder has a file".into()],
            depends_on: needs.iter().map(|t| t.id.clone()).collect(),
            ..Default::default()
        };
        self.setup
            .store
            .create_task(&new)
            .await
            .expect("the test can be set up")
    }

    /// A task whose work, `a/a.txt` with "x", was refused by the reviewer.
    async fn refused(&self) -> Task {
        let task = self.task("a", &[]).await;
        let runner = FakeRunner::answering(|spec| match spec.json_schema {
            Some(_) => review(false, "No."),
            None => works(|p| write(p, "a/a.txt", "x\n")),
        });
        self.run(&runner).await;
        let task = self.get(&task).await;
        assert_eq!(task.status, TaskStatus::NeedsHuman, "{task:?}");
        task
    }

    async fn start(&self, runner: &FakeRunner) {
        let tasks = TaskLoop::new(self.setup.planner(runner), Git).with_limit(LIMIT);
        let started = self.scheduler.start(tasks, &self.setup.project.id, |_| {});
        started.await.expect("the test can be set up");
    }

    async fn run(&self, runner: &FakeRunner) {
        self.start(runner).await;
        let limit = Duration::from_secs(30);
        assert!(self.scheduler.wait(&self.setup.project.id, limit).await);
    }

    async fn get(&self, task: &Task) -> Task {
        self.setup
            .store
            .get_task(&task.id)
            .await
            .expect("the test can be set up")
    }

    async fn project(&self) -> (ProjectStatus, Option<String>) {
        let project = self.setup.store.get_project(&self.setup.project.id).await;
        let project = project.expect("the test can be set up");
        (project.status, project.status_reason)
    }

    async fn skip(&self, task: &Task) -> Result<Task, TaskError> {
        let dir = self.setup.dir.path();
        self.scheduler.skip(&Git, dir, &task.id).await
    }

    async fn accept(&self, task: &Task) -> Result<Task, TaskError> {
        let dir = self.setup.dir.path();
        self.scheduler.accept(&Git, dir, &task.id).await
    }

    async fn patch(&self, task: &Task) -> Option<String> {
        let store = &self.setup.store;
        let patch = patch_of(store, &Git, self.setup.dir.path(), task).await;
        patch.expect("the test can be set up")
    }

    fn folder(&self, task: &Task) -> PathBuf {
        let worktrees = self.setup.dir.path().join("worktrees");
        worktrees.join(&self.setup.project.id).join(&task.id)
    }

    fn on_branch(&self, file: &str) -> String {
        git(self.setup.root(), &["show", &format!("{BRANCH}:{file}")])
    }
}

#[tokio::test]
async fn what_the_person_says_is_in_the_next_prompt() {
    let work = Work::new().await;
    let task = work.refused().await;
    let long = "x".repeat(4_001);
    let refused = work.scheduler.retry(&task.id, &long).await.unwrap_err();
    assert!(refused.to_string().contains("4000 characters"), "{refused}");
    assert_eq!(work.get(&task).await.status, TaskStatus::NeedsHuman);

    let words = "  Use the word rate, {{not}} total.\n";
    let again = work.scheduler.retry(&task.id, words).await.unwrap();
    assert_eq!((again.status, again.attempts), (TaskStatus::Ready, 0));
    assert_eq!(
        again.feedback.as_deref(),
        Some("Use the word rate, {{not}} total.")
    );
    // The old try is no change of this task any more.
    assert_eq!(work.patch(&again).await, None);
    let runner = FakeRunner::new([
        works(|p| {
            assert!(!p.join("a/a.txt").exists(), "it starts from nothing");
            write(p, "a/a.txt", "rate\n");
        }),
        review(true, "Yes."),
    ]);
    work.run(&runner).await;
    let prompt = &runner.specs()[0].prompt;
    assert!(
        prompt.contains("Use the word rate, {{not}} total."),
        "{prompt}"
    );
    assert_eq!(work.on_branch("a/a.txt"), "rate");
}

#[tokio::test]
async fn trying_again_without_a_word_forgets_the_last_one() {
    let work = Work::new().await;
    let task = work.refused().await;
    work.scheduler.retry(&task.id, "Use a rate.").await.unwrap();
    let no = FakeRunner::answering(|spec| match spec.json_schema {
        Some(_) => review(false, "No."),
        None => works(|p| write(p, "a/a.txt", "x\n")),
    });
    work.run(&no).await;
    let again = work.scheduler.retry(&task.id, " \n").await.unwrap();
    assert_eq!(again.feedback, None);
}

#[tokio::test]
async fn a_task_that_is_left_out_lets_the_others_go_on() {
    let work = Work::new().await;
    let stuck = work.refused().await;
    let after = work.task("b", &[&stuck]).await;
    let needs = Some(format!("{} needs you.", stuck.key));
    assert_eq!(work.project().await, (ProjectStatus::Paused, needs));

    let skipped = work.skip(&stuck).await.unwrap();
    assert_eq!(skipped.status, TaskStatus::Skipped);
    assert!(!work.folder(&stuck).exists());
    assert_eq!(work.get(&after).await.status, TaskStatus::Ready);
    // Nothing needs the person, but nothing starts by itself either.
    assert_eq!(work.project().await, (ProjectStatus::Paused, None));
    let again = work.skip(&stuck).await.unwrap_err();
    assert!(again.to_string().contains("it is skipped"), "{again}");

    // The last one ends the project.
    work.skip(&after).await.unwrap();
    assert_eq!(work.project().await.0, ProjectStatus::Completed);
    let milestones = work.setup.store.list_milestones(&work.setup.project.id);
    assert_eq!(milestones.await.unwrap()[0].status, MilestoneStatus::Done);
}

#[tokio::test]
async fn another_reason_for_the_pause_stays() {
    let work = Work::new().await;
    let stuck = work.refused().await;
    work.task("b", &[]).await;
    let (store, id) = (&work.setup.store, &work.setup.project.id);
    let signed_out = Some("Not signed in");
    store
        .set_project_status(id, ProjectStatus::Paused, signed_out)
        .await
        .unwrap();
    work.skip(&stuck).await.unwrap();
    let reason = signed_out.map(String::from);
    assert_eq!(work.project().await, (ProjectStatus::Paused, reason));
}

#[tokio::test]
async fn accepted_work_becomes_the_commit_of_its_task() {
    let work = Work::new().await;
    let task = work.refused().await;
    let patch = work.patch(&task).await.unwrap();
    assert!(patch.contains("+x"), "{patch}");
    // The person repairs something in the folder first.
    write(&work.folder(&task), "a/b.txt", "by hand\n");

    let done = work.accept(&task).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(
        done.status_reason.as_deref(),
        Some("You marked it as done.")
    );
    assert_eq!(work.on_branch("a/a.txt"), "x");
    assert_eq!(work.on_branch("a/b.txt"), "by hand");
    let tip = git(work.setup.root(), &["rev-parse", BRANCH]);
    assert_eq!(done.commit_sha, Some(tip));
    let log = git(work.setup.root(), &["log", "--format=%s", BRANCH, "^main"]);
    assert_eq!(log, "[lodestone] Change a");
    assert!(!work.folder(&task).exists());
    assert_eq!(work.project().await.0, ProjectStatus::Completed);
    let shown = work.patch(&done).await.unwrap();
    assert!(shown.contains("by hand"), "{shown}");
}

#[tokio::test]
async fn a_task_done_by_hand_needs_no_commit() {
    let work = Work::new().await;
    let task = work.task("a", &[]).await;
    let after = work.task("b", &[&task]).await;
    let done = work.accept(&task).await.unwrap();
    assert_eq!((done.status, &done.commit_sha), (TaskStatus::Done, &None));
    assert!(done.summary.unwrap().contains("changed nothing for it"));
    assert_eq!(work.patch(&work.get(&task).await).await, None);
    assert_eq!(work.get(&after).await.status, TaskStatus::Ready);
}

#[tokio::test]
async fn work_that_does_not_fit_any_more_is_not_accepted() {
    let work = Work::new().await;
    let task = work.refused().await;
    // Meanwhile the plan's branch got the same file from another task.
    let (root, beside) = (work.setup.root(), work.setup.dir.path().join("beside"));
    let path = beside.to_string_lossy();
    git(
        root,
        &["worktree", "add", "--quiet", "--detach", &path, BRANCH],
    );
    write(&beside, "a/a.txt", "other\n");
    git(&beside, &["add", "."]);
    git(&beside, &["commit", "--quiet", "-m", "Other"]);
    git(
        &beside,
        &["update-ref", &format!("refs/heads/{BRANCH}"), "HEAD"],
    );

    for _ in 0..2 {
        let refused = work.accept(&task).await.unwrap_err().to_string();
        assert!(refused.contains("same lines of a/a.txt"), "{refused}");
        let still = work.get(&task).await;
        assert_eq!(
            (still.status, still.commit_sha),
            (TaskStatus::NeedsHuman, None)
        );
        assert_eq!(work.on_branch("a/a.txt"), "other");
        // Its work is still there to look at.
        assert!(work.patch(&task).await.unwrap().contains("+x"));
    }
}

#[tokio::test]
async fn nothing_is_decided_about_a_task_while_it_is_worked_on() {
    let work = Work::new().await;
    let task = work.task("a", &[]).await;
    let slow = FakeRunner::answering(|spec| match spec.json_schema {
        Some(_) => review(true, "Yes."),
        None => works(|p| {
            write(p, "a/a.txt", "half\n");
            std::thread::sleep(Duration::from_millis(1_500));
        }),
    });
    work.start(&slow).await;
    let file = work.folder(&task).join("a/a.txt");
    for _ in 0..1_000 {
        if file.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    for refused in [work.skip(&task).await, work.accept(&task).await] {
        let why = refused.unwrap_err().to_string();
        assert!(why.contains("is being worked on"), "{why}");
    }
    assert!(work.scheduler.retry(&task.id, "").await.is_err());
    // Looking is possible, and does not disturb it.
    let seen = work.patch(&work.get(&task).await).await.unwrap();
    assert!(seen.contains("+half"), "{seen}");
    let limit = Duration::from_secs(30);
    assert!(work.scheduler.wait(&work.setup.project.id, limit).await);
    assert_eq!(work.get(&task).await.status, TaskStatus::Done);
}

#[tokio::test]
async fn a_running_project_goes_on_after_a_decision() {
    let work = Work::new().await;
    let first = work.task("a", &[]).await;
    let second = work.task("b", &[&first]).await;
    let third = work.task("c", &[&second]).await;
    let slow = FakeRunner::answering(|spec| match spec.json_schema {
        Some(_) => review(true, "Yes."),
        None if spec.prompt.contains("Change a") => works(|p| {
            write(p, "a/a.txt", "x\n");
            std::thread::sleep(Duration::from_millis(500));
        }),
        None => works(|p| write(p, "c/a.txt", "x\n")),
    });
    work.start(&slow).await;
    work.skip(&second).await.unwrap();
    let limit = Duration::from_secs(30);
    assert!(work.scheduler.wait(&work.setup.project.id, limit).await);
    assert_eq!(work.project().await.0, ProjectStatus::Completed);
    let now = work.get(&third).await;
    assert_eq!(now.status, TaskStatus::Done, "{now:?}");
    assert_eq!(work.get(&second).await.status, TaskStatus::Skipped);
}

#[tokio::test]
async fn a_repository_inside_the_work_is_not_accepted() {
    let work = Work::new().await;
    let task = work.refused().await;
    let inner = work.folder(&task).join("a/inner");
    write(&inner, "b.txt", "b\n");
    git(&inner, &["init", "--quiet"]);
    let refused = work.accept(&task).await.unwrap_err();
    assert!(refused.to_string().contains("repository of its own"));
    assert_eq!(work.get(&task).await.status, TaskStatus::NeedsHuman);
}
