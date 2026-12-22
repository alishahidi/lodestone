//! What the user can do while a session works on a task. Claude Code is faked, git is real.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::{ends_with, review, write, Setup, LIMIT};
use lodestone_domain::{ProjectStatus, RunKind, Task, TaskMessage, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::recover::recover;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::RunSpec;
use serde_json::{json, Value};

/// A project that is worked on.
struct Work {
    setup: Setup,
    scheduler: Scheduler,
    task: Task,
}

impl Work {
    async fn new() -> Self {
        let setup = Setup::new().await;
        let trust = setup.store.trust_project(&setup.project.id).await;
        trust.expect("the test can be set up");
        Self {
            scheduler: Scheduler::new(setup.store.clone()),
            task: setup.task().await,
            setup,
        }
    }

    async fn start(&self, runner: &FakeRunner) {
        let tasks = TaskLoop::new(self.setup.planner(runner), Git).with_limit(LIMIT);
        let started = self.scheduler.start(tasks, &self.setup.project.id, |_| {});
        started.await.expect("it starts");
    }

    /// Waits until nothing works on the project, and gives the task as it is then.
    async fn ended(&self) -> Task {
        let project = &self.setup.project.id;
        let ended = self.scheduler.wait(project, Duration::from_secs(20));
        assert!(ended.await, "it ends");
        self.task().await
    }

    async fn task(&self) -> Task {
        let task = self.setup.store.get_task(&self.task.id).await;
        task.expect("the task is there")
    }

    /// Waits until this many sessions of the task have started.
    async fn sessions(&self, count: usize) {
        for _ in 0..2000 {
            let runs = self.setup.store.list_task_runs(&self.task.id).await;
            let runs = runs.expect("the runs can be read");
            let work = runs.iter().filter(|r| r.kind == RunKind::Execute);
            if work.count() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("session {count} did not start");
    }

    async fn say(&self, text: &str) -> Result<TaskMessage, String> {
        let said = self.scheduler.say(&self.task.id, text).await;
        said.map_err(|e| e.to_string())
    }

    async fn messages(&self) -> Vec<TaskMessage> {
        let messages = self.setup.store.list_messages(&self.task.id).await;
        messages.expect("the messages can be read")
    }
}

/// A session of a few steps, slow enough to talk to it. It names the rate.
fn session() -> FakeScript {
    let mut lines = vec![json!({"type": "system", "subtype": "init", "session_id": "s"})];
    for id in ["a", "b", "c", "d"] {
        let input = json!({"command": "ls"});
        let call = json!({"type": "tool_use", "id": id, "name": "Bash", "input": input});
        lines.push(json!({"type": "assistant", "message": {"id": id, "content": [call]}}));
        let result = json!({"type": "tool_result", "tool_use_id": id, "content": "x"});
        lines.push(json!({"type": "user", "message": {"content": [result]}}));
    }
    let end = json!({"subtype": "success", "is_error": false, "result": "Added the rate."});
    let mut script = ends_with(end);
    let lines = lines.iter().map(Value::to_string);
    script.lines = lines.chain(script.lines).collect();
    let script = script.with_delay(Duration::from_millis(40));
    script.on_start(|spec| write(&spec.cwd, "invoice.txt", "total, rate\n"))
}

fn is_review(spec: &RunSpec) -> bool {
    spec.json_schema.is_some()
}

/// Every session works, and every review agrees.
fn all_well() -> FakeRunner {
    FakeRunner::answering(|spec| {
        if is_review(spec) {
            review(true, "Yes.")
        } else {
            session()
        }
    })
}

#[tokio::test]
async fn a_message_reaches_the_session_and_the_review_knows_it() {
    let work = Work::new().await;
    let runner = all_well();
    work.start(&runner).await;
    work.sessions(1).await;
    work.say("  Also the README.  ").await.unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let messages = work.messages().await;
    assert_eq!(messages[0].text, "Also the README.");
    assert!(messages[0].heard_at.is_some());
    let specs = runner.specs();
    assert_eq!(specs.len(), 2, "one session and its review");
    assert!(specs[0].steerable && specs[0].persist_session);
    assert!(specs[1].prompt.contains("Also the README."));
    assert!(!specs[1].steerable && !specs[1].persist_session);
}

#[tokio::test]
async fn the_next_attempt_hears_it_too() {
    let work = Work::new().await;
    let reviews = std::sync::atomic::AtomicUsize::new(0);
    let runner = FakeRunner::answering(move |spec| {
        if !is_review(spec) {
            return session();
        }
        let first = reviews.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
        review(!first, "It does not name it.")
    });
    work.start(&runner).await;
    work.sessions(1).await;
    work.say("Also the README.").await.unwrap();
    work.sessions(2).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let runs = work
        .setup
        .store
        .list_task_runs(&work.task.id)
        .await
        .unwrap();
    let logs: Vec<String> = runs
        .iter()
        .filter(|r| r.kind == RunKind::Execute)
        .map(|r| std::fs::read_to_string(r.log_path.as_ref().unwrap()).unwrap())
        .collect();
    assert_eq!(logs.len(), 2);
    assert!(logs.iter().all(|log| log.contains("Also the README.")));
}

#[tokio::test]
async fn a_message_that_the_session_missed_is_read_before_the_check() {
    let work = Work::new().await;
    let runner = all_well();
    work.start(&runner).await;
    work.sessions(1).await;
    // Only kept, as when it comes in the moment the session ends.
    let store = &work.setup.store;
    store
        .add_message(&work.task.id, "Also the README.")
        .await
        .unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert!(work.messages().await[0].heard_at.is_some());
    let specs = runner.specs();
    assert_eq!(
        specs[1].resume.as_deref(),
        Some("s"),
        "the same session goes on"
    );
    assert_eq!(specs[1].cwd, specs[0].cwd);
    assert!(is_review(&specs[2]));
}

#[tokio::test]
async fn a_message_needs_words_and_somebody_who_reads_it() {
    let work = Work::new().await;
    let nobody = work.say("Hello").await.unwrap_err();
    assert!(nobody.contains("nobody would read it"), "{nobody}");
    work.start(&all_well()).await;
    work.sessions(1).await;
    assert!(work.say(" \n").await.is_err());
    assert!(work.say(&"a".repeat(4_001)).await.is_err());
    assert!(work.messages().await.is_empty());
    work.ended().await;
}

#[tokio::test]
async fn what_was_said_stays_when_a_person_tries_the_task_again() {
    let work = Work::new().await;
    let runner = FakeRunner::answering(|spec| {
        if is_review(spec) {
            review(false, "It does not name it.")
        } else {
            session()
        }
    });
    work.start(&runner).await;
    work.sessions(1).await;
    work.say("Also the README.").await.unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::NeedsHuman);
    let task = &work.task.id;
    let ready = work.scheduler.retry(task, "Use cents.").await.unwrap();
    let feedback = ready.feedback.unwrap();
    let (before, now) = (feedback.find("README"), feedback.find("Use cents."));
    assert!(before.is_some() && before < now, "{feedback}");
    assert_eq!(ready.status_reason.as_deref(), Some("You said: Use cents."));
    // They are not said a second time on their own.
    assert!(work.messages().await.is_empty());
}

impl Work {
    /// Starts, and pauses the task in the middle of its first session.
    async fn paused(runner: &FakeRunner) -> Self {
        let work = Self::new().await;
        work.start(runner).await;
        work.sessions(1).await;
        let paused = work.scheduler.pause_task(&work.task.id).await;
        paused.expect("it can be paused");
        assert_eq!(work.ended().await.status, TaskStatus::Paused);
        work
    }

    async fn project(&self) -> lodestone_domain::Project {
        let project = self.setup.store.get_project(&self.setup.project.id).await;
        project.expect("the project is there")
    }

    /// Resumes the task and its project, until nothing is left to do.
    async fn goes_on(&self, runner: &FakeRunner) -> Task {
        let resumed = self.scheduler.resume_task(&self.task.id).await;
        resumed.expect("it can go on");
        self.start(runner).await;
        self.ended().await
    }
}

#[tokio::test]
async fn a_paused_task_goes_on_with_its_session_and_its_folder() {
    let runner = all_well();
    let work = Work::paused(&runner).await;
    let project = work.project().await;
    assert_eq!(project.status, ProjectStatus::Paused);
    let why = format!("{} is paused.", work.task.key);
    assert_eq!(project.status_reason, Some(why));
    assert_eq!(work.task().await.attempts, 0);
    // It can be told something meanwhile.
    work.say("Also the README.").await.unwrap();
    assert!(work.messages().await[0].heard_at.is_none());

    let done = work.goes_on(&runner).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    assert!(work.messages().await[0].heard_at.is_some());
    let specs = runner.specs();
    assert_eq!(specs.len(), 3, "two parts of one session, and the review");
    assert_eq!(specs[1].resume.as_deref(), Some("s"));
    assert_eq!(specs[1].cwd, specs[0].cwd);
    assert!(specs[1].cost_before > 0.0);
    assert!(specs[1].prompt.starts_with("Go on"));
}

#[tokio::test]
async fn a_paused_task_waits_also_when_lodestone_was_closed() {
    let runner = all_well();
    let mut work = Work::paused(&runner).await;
    let folder = runner.specs()[0].cwd.clone();
    let (store, dir) = (work.setup.store.clone(), work.setup.dir.path().to_owned());
    recover(&store, &Git, &dir).await.unwrap();
    assert_eq!(work.task().await.status, TaskStatus::Paused);
    assert!(folder.exists(), "its folder stays");
    work.scheduler = Scheduler::new(store.clone());
    // Resumed, and closed again before it began.
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    recover(&store, &Git, &dir).await.unwrap();
    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(runner.specs()[1].resume.as_deref(), Some("s"));
}

#[tokio::test]
async fn a_resumed_task_that_is_stopped_at_once_keeps_its_session() {
    let runner = all_well();
    let work = Work::paused(&runner).await;
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start(&runner).await;
    while work.task().await.status != TaskStatus::InProgress {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    work.scheduler.stop(&work.setup.project.id).await.unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::Ready);
    assert_eq!(runner.specs().len(), 1, "it was stopped before the session");
    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(runner.specs()[1].resume.as_deref(), Some("s"));
}

#[tokio::test]
async fn resuming_the_project_resumes_its_task_when_nothing_else_is_left() {
    let runner = all_well();
    let work = Work::paused(&runner).await;
    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(work.project().await.status, ProjectStatus::Completed);
    assert_eq!(runner.specs()[1].resume.as_deref(), Some("s"));
}

#[tokio::test]
async fn a_task_paused_before_its_session_starts_afterwards_as_usual() {
    let work = Work::new().await;
    let runner = all_well();
    work.start(&runner).await;
    while work.task().await.status != TaskStatus::InProgress {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    work.scheduler.pause_task(&work.task.id).await.unwrap();
    assert!(work.scheduler.is_pausing(&work.task.id).await);
    assert_eq!(work.ended().await.status, TaskStatus::Paused);
    assert!(!work.scheduler.is_pausing(&work.task.id).await);
    assert!(runner.specs().is_empty(), "nothing was spent");
    assert_eq!(work.goes_on(&runner).await.status, TaskStatus::Done);
    assert_eq!(runner.specs()[0].resume, None);
}

#[tokio::test]
async fn a_paused_task_can_be_decided_about() {
    let work = Work::paused(&all_well()).await;
    let (scheduler, dir) = (&work.scheduler, work.setup.dir.path());
    let done = scheduler.accept(&Git, dir, &work.task.id).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert!(done.commit_sha.is_some(), "what it did so far is kept");
    assert_eq!(work.project().await.status, ProjectStatus::Completed);

    let work = Work::paused(&all_well()).await;
    let (scheduler, dir) = (&work.scheduler, work.setup.dir.path());
    let skipped = scheduler.skip(&Git, dir, &work.task.id).await.unwrap();
    assert_eq!(skipped.status, TaskStatus::Skipped);
}

#[tokio::test]
async fn only_what_runs_is_paused_and_only_what_is_paused_resumed() {
    let work = Work::new().await;
    let refused = work.scheduler.pause_task(&work.task.id).await;
    assert!(refused.unwrap_err().to_string().contains(&work.task.key));
    let refused = work.scheduler.resume_task(&work.task.id).await;
    assert!(refused.unwrap_err().to_string().contains("not paused"));
}

#[tokio::test]
async fn everything_pauses_and_goes_on_where_it_was() {
    let work = Work::new().await;
    let runner = all_well();
    work.start(&runner).await;
    work.sessions(1).await;
    let id = &work.setup.project.id;
    assert_eq!(work.scheduler.pause_all().await.unwrap(), 1);
    assert_eq!(work.project().await.status, ProjectStatus::Paused);
    assert_eq!(work.ended().await.status, TaskStatus::Paused);
    // Also after Lodestone was closed.
    let (store, dir) = (&work.setup.store, work.setup.dir.path());
    recover(store, &Git, dir).await.unwrap();
    let paused = work.scheduler.paused_with_all().await.unwrap();
    assert_eq!(paused, std::slice::from_ref(id));

    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(runner.specs()[1].resume.as_deref(), Some("s"));
    assert!(work.scheduler.paused_with_all().await.unwrap().is_empty());
}

#[tokio::test]
async fn resuming_everything_at_once_does_not_leave_a_task_behind() {
    let work = Work::new().await;
    let runner = all_well();
    work.start(&runner).await;
    work.sessions(1).await;
    work.scheduler.pause_all().await.unwrap();
    // The step still runs, so the session pauses after the project goes on.
    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(runner.specs()[1].resume.as_deref(), Some("s"));
}

#[tokio::test]
async fn what_the_user_paused_alone_stays_paused_when_everything_goes_on() {
    let work = Work::new().await;
    let new = lodestone_store::NewTask {
        project_id: work.setup.project.id.clone(),
        title: "Write the notes".into(),
        scope_paths: vec!["notes/**".into()],
        acceptance_criteria: vec!["They are there".into()],
        ..Default::default()
    };
    let other = work.setup.store.create_task(&new).await.unwrap();
    let runner = FakeRunner::answering(|spec| {
        if is_review(spec) {
            return review(true, "Yes.");
        }
        let notes = spec.prompt.contains("Write the notes");
        let file = if notes { "notes/a.md" } else { "invoice.txt" };
        session().on_start(move |spec| write(&spec.cwd, file, "rate\n"))
    });
    work.start(&runner).await;
    work.sessions(1).await;
    work.scheduler.pause_task(&work.task.id).await.unwrap();
    work.scheduler.pause_all().await.unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::Paused);
    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Paused);
    let other = work.setup.store.get_task(&other.id).await.unwrap();
    assert_eq!(other.status, TaskStatus::Done);
}

#[tokio::test]
async fn a_cancelled_task_needs_a_person_and_keeps_why_and_its_work() {
    let work = Work::new().await;
    let runner = all_well();
    work.start(&runner).await;
    work.sessions(1).await;
    let cancelled = work.scheduler.cancel_task(&work.task.id, " Wrong file. ");
    cancelled.await.unwrap();
    let task = work.ended().await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    let why = "You cancelled it: Wrong file.";
    assert_eq!(task.status_reason.as_deref(), Some(why));
    assert_eq!(task.attempts, 0);
    assert!(runner.specs()[0].cwd.exists(), "its folder stays");
    let why = format!("{} needs you.", work.task.key);
    assert_eq!(work.project().await.status_reason, Some(why));
    // The next try is told why, and starts from nothing.
    let ready = work.scheduler.retry(&task.id, "Use cents.").await.unwrap();
    let feedback = ready.feedback.unwrap();
    assert!(feedback.starts_with("Wrong file."), "{feedback}");
    assert!(feedback.ends_with("Use cents."), "{feedback}");
    work.start(&runner).await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(runner.specs()[1].resume, None);
}

#[tokio::test]
async fn a_paused_task_can_be_cancelled_but_not_one_that_waits() {
    let work = Work::paused(&all_well()).await;
    let cancel = |why: &'static str| work.scheduler.cancel_task(&work.task.id, why);
    assert!(cancel(Box::leak("a".repeat(4_001).into())).await.is_err());
    cancel("").await.unwrap();
    let task = work.task().await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    assert_eq!(task.status_reason.as_deref(), Some("You cancelled it."));
    let why = format!("{} needs you.", work.task.key);
    assert_eq!(work.project().await.status_reason, Some(why));
    assert!(cancel("Again").await.is_err());
}
