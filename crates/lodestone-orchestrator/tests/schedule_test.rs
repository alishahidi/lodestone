//! A whole project worked on by itself: which tasks run, when, and what stops them. Claude Code is
//! faked, git and the project's commands are real.
#![cfg(unix)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{changed, ends_with, git, read, review, works, write, Setup, LIMIT};
use lodestone_domain::{MilestoneStatus, Project, ProjectStatus, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::run::{TaskError, TaskLoop, TaskStep};
use lodestone_orchestrator::schedule::{Scheduler, WorkEvent};
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::RunSpec;
use lodestone_store::{NewMilestone, NewProject, NewTask};
use serde_json::json;

const BRANCH: &str = "main";

/// A project with a plan, and what works on it.
struct Work {
    setup: Setup,
    scheduler: Scheduler,
    milestone: String,
}

impl Work {
    async fn new() -> Self {
        let setup = Setup::new().await;
        let trust = setup.store.trust_project(&setup.project.id).await;
        trust.expect("the test can be set up");
        let scheduler = Scheduler::new(setup.store.clone());
        let mut work = Self {
            setup,
            scheduler,
            milestone: String::new(),
        };
        work.milestone = work.milestone("Rates", 1).await;
        work
    }

    fn id(&self) -> &str {
        &self.setup.project.id
    }

    async fn milestone(&self, title: &str, order: i64) -> String {
        let new = NewMilestone {
            project_id: self.id().into(),
            title: title.into(),
            order,
            branch: Some(BRANCH.into()),
            ..Default::default()
        };
        let made = self.setup.store.create_milestone(&new).await;
        made.expect("the test can be set up").id
    }

    /// A task that may change one folder, named like it.
    async fn task_in(&self, milestone: &str, folder: &str, needs: &[&Task]) -> Task {
        let new = NewTask {
            project_id: self.id().into(),
            milestone_id: Some(milestone.into()),
            title: format!("Change {folder}"),
            scope_paths: vec![format!("{folder}/**")],
            acceptance_criteria: vec!["The folder has a file".into()],
            depends_on: needs.iter().map(|t| t.id.clone()).collect(),
            ..Default::default()
        };
        let made = self.setup.store.create_task(&new).await;
        made.expect("the test can be set up")
    }

    async fn task(&self, folder: &str, needs: &[&Task]) -> Task {
        self.task_in(&self.milestone, folder, needs).await
    }

    async fn at_once(&self, tasks: u8) {
        let mut settings = self.project().await.settings;
        settings.concurrency = tasks;
        let store = &self.setup.store;
        let set = store.update_project_settings(self.id(), &settings).await;
        set.expect("the test can be set up");
    }

    async fn start(&self, runner: &FakeRunner) -> Result<Project, TaskError> {
        self.start_and_hear(runner, |_| {}).await
    }

    async fn start_and_hear(
        &self,
        runner: &FakeRunner,
        on_event: impl Fn(WorkEvent) + Send + Sync + 'static,
    ) -> Result<Project, TaskError> {
        let tasks = TaskLoop::new(self.setup.planner(runner), Git).with_limit(LIMIT);
        self.scheduler.start(tasks, self.id(), on_event).await
    }

    async fn project(&self) -> Project {
        let project = self.setup.store.get_project(self.id()).await;
        project.expect("the project is there")
    }

    /// Waits until nothing works on the project any more.
    async fn ended(&self) -> Project {
        let limit = Duration::from_secs(30);
        assert!(self.scheduler.wait(self.id(), limit).await, "it ends");
        self.project().await
    }

    async fn statuses(&self) -> Vec<TaskStatus> {
        let tasks = self.setup.store.list_tasks(self.id()).await;
        let tasks = tasks.expect("the tasks are there");
        tasks.iter().map(|t| t.status).collect()
    }

    /// The commits of the tasks whose work came into the folder, the first one first.
    async fn log(&self) -> String {
        let mut tasks = self
            .setup
            .store
            .list_tasks(self.id())
            .await
            .expect("the tasks can be read");
        tasks.retain(|t| t.status == TaskStatus::Done);
        tasks.sort_by_key(|t| t.updated_at);
        let commits = tasks.iter().filter_map(|t| t.commit_sha.as_deref());
        let subject = |c: &str| git(self.setup.root(), &["log", "-1", "--format=%s", c]);
        commits.map(subject).collect::<Vec<_>>().join("\n")
    }
}

/// The folder a run is about, from its prompt.
fn folder_of(spec: &RunSpec) -> String {
    let text = spec.prompt.split("Change ").nth(1).unwrap_or_default();
    text.chars().take_while(|c| c.is_alphanumeric()).collect()
}

fn is_review(spec: &RunSpec) -> bool {
    spec.json_schema.is_some()
}

/// Does every task as it should be.
fn does(spec: &RunSpec) -> FakeScript {
    if is_review(spec) {
        return review(true, "Yes.");
    }
    let file = format!("{}/a.txt", folder_of(spec));
    works(move |p| write(p, &file, "x\n"))
}

#[tokio::test]
async fn a_plan_runs_to_its_end_in_order() {
    let work = Work::new().await;
    let reports = work.milestone("Reports", 2).await;
    // Made first, but it belongs to the later milestone.
    work.task_in(&reports, "reports", &[]).await;
    let rates = work.task("rates", &[]).await;
    let invoice = work.task("invoice", &[&rates]).await;
    let changes = Arc::new(AtomicUsize::new(0));
    let heard = Arc::clone(&changes);
    let steps = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&steps);
    let started = work
        .start_and_hear(&FakeRunner::answering(does), move |event| match event {
            WorkEvent::Changed => {
                heard.fetch_add(1, Ordering::Relaxed);
            }
            WorkEvent::Progress { task_id, progress } => {
                seen.lock().unwrap().push((task_id, progress.step));
            }
        })
        .await
        .unwrap();
    assert_eq!(started.status, ProjectStatus::Running);

    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Completed);
    assert_eq!(work.statuses().await, [TaskStatus::Done; 3]);
    let expected = ["rates", "invoice", "reports"].map(|f| format!("[lodestone] Change {f}"));
    assert_eq!(work.log().await, expected.join("\n"));
    let milestones = work.setup.store.list_milestones(work.id()).await.unwrap();
    assert!(milestones.iter().all(|m| m.status == MilestoneStatus::Done));
    assert!(changes.load(Ordering::Relaxed) >= 4);
    let steps = steps.lock().unwrap();
    assert!(steps.contains(&(invoice.id, TaskStep::Checking)));
    let root = work.setup.root();
    assert_eq!(git(root, &["worktree", "list"]).lines().count(), 1);
    let own = "invoice/a.txt\nrates/a.txt\nreports/a.txt";
    assert_eq!(changed(root), own);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tasks_run_side_by_side_but_not_on_the_same_files() {
    let work = Work::new().await;
    work.at_once(3).await;
    for folder in ["a", "b", "c", "d"] {
        work.task(folder, &[]).await;
    }
    // The same files as the first one.
    work.task("a", &[]).await;
    let running = Arc::new(Mutex::new((Vec::<String>::new(), 0)));
    let seen = Arc::clone(&running);
    let runner = FakeRunner::answering(move |spec| {
        let folder = folder_of(spec);
        let mut now = seen.lock().unwrap();
        if is_review(spec) {
            now.0.retain(|f| *f != folder);
            return review(true, "Yes.");
        }
        assert!(!now.0.contains(&folder), "{folder} is worked on twice");
        now.0.push(folder.clone());
        now.1 = now.1.max(now.0.len());
        works(move |p| {
            let file = p.join(&folder).join("a.txt");
            let before = std::fs::read_to_string(file).unwrap_or_default();
            write(p, &format!("{folder}/a.txt"), &format!("{before}x\n"));
        })
        // Long enough to meet: their folders are made one after the other.
        .with_delay(Duration::from_millis(1_500))
    });
    work.start(&runner).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Completed, "{project:?}");
    assert_eq!(running.lock().unwrap().1, 3);
    assert_eq!(work.log().await.lines().count(), 5, "one commit for each");
    let both = read(work.setup.root(), "a/a.txt");
    assert_eq!(both, "x\nx");
}

#[tokio::test]
async fn a_task_that_needs_a_person_holds_only_what_waits_for_it() {
    let work = Work::new().await;
    let stuck = work.task("stuck", &[]).await;
    work.task("after", &[&stuck]).await;
    work.task("other", &[]).await;
    let runner = FakeRunner::answering(|spec| {
        let no = is_review(spec) && folder_of(spec) == "stuck";
        if no {
            review(false, "No.")
        } else {
            does(spec)
        }
    });
    work.start(&runner).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let reason = format!("{} needs you.", stuck.key);
    assert_eq!(project.status_reason, Some(reason));
    use TaskStatus::*;
    assert_eq!(work.statuses().await, [NeedsHuman, Todo, Done]);

    // Tried again by the person, it goes on with the rest.
    let task = work.scheduler.retry(&stuck.id, "").await.unwrap();
    assert_eq!((task.status, task.attempts), (Ready, 0));
    // The project could not start then, and the person presses the button again.
    let task = work.scheduler.retry(&stuck.id, "Again.").await.unwrap();
    assert_eq!(task.feedback.as_deref(), Some("Again."));
    work.start(&FakeRunner::answering(does)).await.unwrap();
    assert_eq!(work.ended().await.status, ProjectStatus::Completed);
    assert_eq!(work.statuses().await, [Done; 3]);
    let again = work.scheduler.retry(&stuck.id, "").await.unwrap_err();
    assert!(again.to_string().contains("it is done"), "{again}");
}

#[tokio::test]
async fn what_is_wrong_for_every_task_pauses_the_project_at_once() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    work.task("b", &[]).await;
    let signed_out = FakeRunner::answering(|_| {
        let result = json!({"subtype": "success", "is_error": true, "result": "Not signed in"});
        ends_with(result)
    });
    work.start(&signed_out).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    assert_eq!(project.status_reason.as_deref(), Some("Not signed in"));
    assert_eq!(signed_out.specs().len(), 1, "no other task tried it");
    assert_eq!(work.statuses().await, [TaskStatus::Ready; 2]);
    assert_eq!(work.log().await, "");
}

#[tokio::test]
async fn work_that_met_the_limit_of_the_plan_goes_on_after_it_when_the_user_wants_that() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    let ends = lodestone_store::now_ms() / 1_000 + 3_600;
    let limited = move |spec: &RunSpec| {
        let stopped =
            json!({"subtype": "success", "is_error": true, "result": "You've hit your limit"});
        let mut script = ends_with(stopped);
        let info = json!({"status": "rejected", "resetsAt": ends});
        let said = json!({"type": "rate_limit_event", "rate_limit_info": info});
        script.lines.insert(0, said.to_string());
        if spec.resume.is_some() {
            does(spec)
        } else {
            script
        }
    };
    // Off at first: it says when, and waits for the user.
    let runner = FakeRunner::answering(limited);
    work.start(&runner).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let why = project.status_reason.unwrap();
    assert!(
        why.contains("The limit of your Claude plan is reached. It ends "),
        "{why}"
    );
    assert_eq!(work.statuses().await, [TaskStatus::Paused]);
    let later = ends * 1_000 + 120_000;
    assert!(work.scheduler.over_limits(later).await.unwrap().is_empty());

    work.scheduler.go_on_after_limit(true).await.unwrap();
    let fresh = Work::new().await;
    fresh.task("a", &[]).await;
    fresh.scheduler.go_on_after_limit(true).await.unwrap();
    let runner = FakeRunner::answering(move |spec| match spec.resume {
        Some(_) => works(|p| write(p, "a/a.txt", "x\n")),
        None if is_review(spec) => review(true, "Yes."),
        None => limited(spec),
    });
    fresh.start(&runner).await.unwrap();
    let project = fresh.ended().await;
    assert!(project
        .status_reason
        .unwrap()
        .ends_with("Lodestone goes on by itself then."));
    assert!(
        fresh
            .scheduler
            .over_limits(ends * 1_000)
            .await
            .unwrap()
            .is_empty(),
        "not yet"
    );
    // The user's own pause counts more.
    let over = fresh.scheduler.over_limits(later).await.unwrap();
    assert_eq!(over, [fresh.id()]);
    let tasks = TaskLoop::new(fresh.setup.planner(&runner), Git).with_limit(LIMIT);
    fresh
        .scheduler
        .go_on(tasks, fresh.id(), None, |_| {})
        .await
        .unwrap();
    assert_eq!(fresh.ended().await.status, ProjectStatus::Completed);
    assert_eq!(fresh.statuses().await, [TaskStatus::Done]);
}

#[tokio::test]
async fn a_task_that_cannot_start_is_blocked_and_the_others_go_on() {
    let work = Work::new().await;
    let vague = NewTask {
        project_id: work.id().into(),
        milestone_id: Some(work.milestone.clone()),
        title: "Vague".into(),
        ..Default::default()
    };
    let vague = work.setup.store.create_task(&vague).await.unwrap();
    work.task("a", &[]).await;
    work.start(&FakeRunner::answering(does)).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    use TaskStatus::*;
    assert_eq!(work.statuses().await, [Blocked, Done]);
    let vague = work.setup.store.get_task(&vague.id).await.unwrap();
    let reason = vague.status_reason.unwrap();
    assert!(reason.contains("needs acceptance criteria"), "{reason}");
}

/// Waits until this many tasks are worked on by Claude Code.
async fn wait_for_runs(runner: &FakeRunner, count: usize) {
    for _ in 0..500 {
        if runner.specs().len() >= count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} runs instead of {count}", runner.specs().len());
}

#[tokio::test]
async fn pause_lets_the_running_task_finish_and_resume_goes_on() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    work.task("b", &[]).await;
    let slow = FakeRunner::answering(|spec| does(spec).with_delay(Duration::from_millis(300)));
    work.start(&slow).await.unwrap();
    wait_for_runs(&slow, 1).await;
    let paused = work.scheduler.pause(work.id()).await.unwrap();
    assert_eq!(paused.status, ProjectStatus::Paused);
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    assert_eq!(project.status_reason, None, "the person knows why");
    use TaskStatus::*;
    assert_eq!(work.statuses().await, [Done, Ready]);

    work.start(&slow).await.unwrap();
    assert_eq!(work.ended().await.status, ProjectStatus::Completed);
}

#[tokio::test]
async fn resume_while_the_last_task_finishes_goes_on_without_a_break() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    work.task("b", &[]).await;
    let slow = FakeRunner::answering(|spec| does(spec).with_delay(Duration::from_millis(300)));
    work.start(&slow).await.unwrap();
    wait_for_runs(&slow, 1).await;
    work.scheduler.pause(work.id()).await.unwrap();
    // The same one goes on: this runner is never asked.
    let unused = FakeRunner::default();
    work.start(&unused).await.unwrap();
    assert_eq!(work.ended().await.status, ProjectStatus::Completed);
    assert_eq!(work.log().await.lines().count(), 2);
}

#[tokio::test]
async fn stop_ends_the_running_tasks_and_the_project_is_paused() {
    let work = Work::new().await;
    work.at_once(2).await;
    work.task("a", &[]).await;
    work.task("b", &[]).await;
    let endless = FakeRunner::answering(|spec| does(spec).with_delay(Duration::from_secs(60)));
    work.start(&endless).await.unwrap();
    wait_for_runs(&endless, 2).await;
    work.scheduler.stop(work.id()).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    assert_eq!(project.status_reason, None);
    assert_eq!(work.statuses().await, [TaskStatus::Ready; 2]);

    work.start(&FakeRunner::answering(does)).await.unwrap();
    assert_eq!(work.ended().await.status, ProjectStatus::Completed);
}

#[tokio::test]
async fn closing_the_app_stops_everything_and_starts_nothing() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    let endless = FakeRunner::answering(|spec| does(spec).with_delay(Duration::from_secs(60)));
    work.start(&endless).await.unwrap();
    wait_for_runs(&endless, 1).await;
    assert!(work.scheduler.shut_down(Duration::from_secs(10)).await);
    let project = work.project().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let reason = project.status_reason.unwrap();
    assert!(reason.contains("was closed"), "{reason}");
    assert_eq!(work.statuses().await, [TaskStatus::Ready]);
    let refused = work.start(&FakeRunner::default()).await.unwrap_err();
    assert!(refused.to_string().contains("closing"), "{refused}");
}

#[tokio::test]
async fn nothing_starts_without_trust_or_without_a_task() {
    let work = Work::new().await;
    let refused = work.start(&FakeRunner::default()).await.unwrap_err();
    assert!(refused.to_string().contains("no task"), "{refused}");
    let setup = Setup::new().await;
    setup.task().await;
    let scheduler = Scheduler::new(setup.store.clone());
    let tasks = TaskLoop::new(setup.planner(&FakeRunner::default()), Git);
    let refused = scheduler.start(tasks, &setup.project.id, |_| {}).await;
    assert!(matches!(refused, Err(TaskError::NotTrusted)));
    let project = setup.store.get_project(&setup.project.id).await.unwrap();
    assert_eq!(project.status, ProjectStatus::Draft);
}

#[tokio::test]
async fn a_deleted_project_ends_its_work() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    let endless = FakeRunner::answering(|spec| does(spec).with_delay(Duration::from_secs(60)));
    work.start(&endless).await.unwrap();
    wait_for_runs(&endless, 1).await;
    work.setup.store.delete_project(work.id()).await.unwrap();
    work.scheduler.stop(work.id()).await.unwrap_err();
    let limit = Duration::from_secs(10);
    assert!(work.scheduler.wait(work.id(), limit).await);
}

#[tokio::test]
async fn a_task_that_breaks_down_does_not_hang_the_project() {
    let work = Work::new().await;
    work.task("a", &[]).await;
    let runner = FakeRunner::answering(|_| panic!("a fault in Lodestone itself"));
    work.start(&runner).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    assert!(project.status_reason.is_some());
    assert_eq!(work.statuses().await, [TaskStatus::Ready]);
}

#[tokio::test]
async fn a_task_waits_until_the_one_in_another_project_is_done() {
    let work = Work::new().await;
    let store = &work.setup.store;
    let other = NewProject {
        workspace_id: work.project().await.workspace_id,
        name: "shared-lib".into(),
        root_path: "/tmp/acme/shared-lib".into(),
        stack_hint: String::new(),
        settings: Default::default(),
    };
    let there = NewTask {
        project_id: store.create_project(&other).await.unwrap().id,
        title: "Rename the field".into(),
        ..Default::default()
    };
    let there = store.create_task(&there).await.unwrap();
    work.task("free", &[]).await;
    let waits = work.task("held", &[&there]).await;

    work.start(&FakeRunner::answering(does)).await.unwrap();
    let project = work.ended().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let why = "What is left waits for tasks of other projects.";
    assert_eq!(project.status_reason.as_deref(), Some(why));
    assert_eq!(work.statuses().await, [TaskStatus::Done, TaskStatus::Todo]);

    for to in [
        TaskStatus::Ready,
        TaskStatus::InProgress,
        TaskStatus::Verifying,
        TaskStatus::Done,
    ] {
        store.set_task_status(&there.id, to, None).await.unwrap();
    }
    work.start(&FakeRunner::answering(does)).await.unwrap();
    assert_eq!(work.ended().await.status, ProjectStatus::Completed);
    let done = store.get_task(&waits.id).await.unwrap();
    assert_eq!(
        (done.status, done.depends_on),
        (TaskStatus::Done, vec![there.id])
    );
}
