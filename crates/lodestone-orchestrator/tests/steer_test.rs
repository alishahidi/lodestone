//! What the user can do while a session works on a task. Claude Code is faked, git is real.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::{ends_with, review, write, Setup, LIMIT};
use lodestone_domain::{RunKind, Task, TaskMessage, TaskStatus};
use lodestone_git::Git;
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
