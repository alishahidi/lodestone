//! The checkpoints of a session. Claude Code is a small script, so that it changes files between its
//! lines as the real one does; git is real.
#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::{git, write, write_program, Setup, LIMIT};
use lodestone_domain::{Checkpoint, CheckpointKind, RunKind, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::checkpoints::checkpoints_of;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_planner::run::Planner;
use lodestone_runner::ClaudeRunner;

/// What a session is made of: `tool id name parent`, `result id parent`, and `wait_for name`, which
/// waits until the test says that it may go on.
const START: &str = r##"#!/bin/bash
here=$(dirname "$0")
case "$*" in *--input-format*) read -r prompt ;; *) prompt=$(cat) ;; esac
end='"type":"result","subtype":"success","is_error":false,"session_id":"s","total_cost_usd":0.01,"usage":{"input_tokens":10,"output_tokens":5}'
case "$*" in *json-schema*)
  met=true; [ -e "$here/refuse" ] && met=false && rm "$here/refuse"
  echo "{$end,\"structured_output\":{\"criteria\":[{\"number\":1,\"met\":$met,\"reason\":\"Yes.\"}]}}"; exit ;;
esac
parent() { [ -n "$1" ] && echo "\"$1\"" || echo null; }
tool() {
  echo "{\"type\":\"assistant\",\"message\":{\"id\":\"m\",\"content\":[{\"type\":\"tool_use\",\"id\":\"$1\",\"name\":\"$2\",\"input\":{}}]},\"parent_tool_use_id\":$(parent "$3"),\"uuid\":\"call-$1\"}"
}
result() {
  echo "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"$1\",\"content\":\"x\"}]},\"parent_tool_use_id\":$(parent "$2"),\"uuid\":\"line-$1\"}"
}
wait_for() { touch "$here/at-$1"; until [ -e "$here/go-$1" ]; do sleep 0.01; done; }
# Waits until it is told to stop, as a session that is paused is.
until_paused() {
  read -r order
  echo '{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"s","total_cost_usd":0.004,"usage":{"input_tokens":3,"output_tokens":2},"errors":["stopped"]}'
  exit
}
echo '{"type":"system","subtype":"init","session_id":"s"}'
"##;

const END: &str = "\necho \"{$end,\\\"result\\\":\\\"Added the rate.\\\"}\"\n";

/// A project that is worked on by such a session.
struct Work {
    setup: Setup,
    scheduler: Scheduler,
    task: Task,
}

impl Work {
    async fn new(session: &str) -> Self {
        let setup = Setup::new().await;
        let trust = setup.store.trust_project(&setup.project.id).await;
        trust.expect("the test can be set up");
        let work = Self {
            scheduler: Scheduler::new(setup.store.clone()),
            task: setup.task().await,
            setup,
        };
        work.plays(session);
        work
    }

    fn file(&self, name: &str) -> PathBuf {
        self.setup.dir.path().join(name)
    }

    /// What the next sessions do.
    fn plays(&self, session: &str) {
        write_program(&self.file("claude"), &format!("{START}{session}{END}"));
    }

    async fn start(&self) {
        let runner = ClaudeRunner::new(self.file("claude"));
        let dir = self.setup.dir.path();
        let planner = Planner::new(runner, self.setup.store.clone(), dir);
        let tasks = TaskLoop::new(planner, Git).with_limit(LIMIT);
        let started = self.scheduler.start(tasks, &self.setup.project.id, |_| {});
        started.await.expect("it starts");
    }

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

    fn folder(&self) -> PathBuf {
        let project = &self.setup.project.id;
        self.file("worktrees").join(project).join(&self.task.id)
    }

    /// The checkpoints as the user sees them.
    async fn seen(&self) -> Vec<Checkpoint> {
        let (store, dir) = (&self.setup.store, self.setup.dir.path());
        let seen = checkpoints_of(store, &Git, dir, &self.task().await).await;
        seen.expect("they can be read")
    }

    /// Waits until the session is at this place.
    async fn is_at(&self, place: &str) {
        self.until(|| self.file(&format!("at-{place}")).exists())
            .await;
    }

    async fn until(&self, so: impl Fn() -> bool) {
        for _ in 0..2000 {
            if so() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("it did not come so far");
    }

    /// Waits until there are this many checkpoints.
    async fn has(&self, count: usize) -> Vec<Checkpoint> {
        for _ in 0..2000 {
            let seen = self.seen().await;
            if seen.len() >= count {
                assert_eq!(seen.len(), count, "{seen:?}");
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("checkpoint {count} did not come");
    }

    fn go(&self, place: &str) {
        write(self.setup.dir.path(), &format!("go-{place}"), "");
    }

    /// The text of a file at a checkpoint.
    fn read(&self, checkpoint: &Checkpoint, file: &str) -> String {
        let what = format!("{}:{file}", checkpoint.commit_sha);
        git(&self.folder(), &["show", &what])
    }
}

/// What a checkpoint says about itself: kind, call, message, files.
fn facts(c: &Checkpoint) -> (CheckpointKind, Option<&str>, Option<&str>, Vec<&str>) {
    let files = c.files.iter().map(String::as_str).collect();
    (c.kind, c.call.as_deref(), c.message.as_deref(), files)
}

use CheckpointKind::{Edit, Start};

#[tokio::test]
async fn each_step_that_changed_files_has_a_checkpoint_while_the_session_goes_on() {
    let work = Work::new(
        r#"
tool read Read; result read
tool edit Edit; echo "total, rate" > invoice.txt; result edit
wait_for one
tool look Bash; result look
tool agent Agent
tool inner Write agent; mkdir -p src; echo "RATE = 2" > src/rate.py; result inner agent
wait_for two
result agent
tool gone Bash; rm src/rate.py; result gone
wait_for three
"#,
    )
    .await;
    assert!(work.seen().await.is_empty(), "nothing is there yet");
    work.start().await;
    let one = work.has(2).await;
    assert_eq!(facts(&one[0]), (Start, None, None, vec![]));
    let edit = (Edit, Some("edit"), Some("line-edit"), vec!["invoice.txt"]);
    assert_eq!(facts(&one[1]), edit);
    assert_eq!(work.read(&one[0], "invoice.txt"), "total");
    assert_eq!(work.read(&one[1], "invoice.txt"), "total, rate");
    work.go("one");

    // The subagent has a place of its own, where the session cannot go on. `look` changed nothing.
    let two = work.has(3).await;
    let inner = (Edit, Some("inner"), Some("line-look"), vec!["src/rate.py"]);
    assert_eq!(facts(&two[2]), inner);
    work.go("two");
    let three = work.has(4).await;
    let gone = (Edit, Some("gone"), Some("line-gone"), vec!["src/rate.py"]);
    assert_eq!(facts(&three[3]), gone);
    assert_eq!(work.read(&three[2], "src/rate.py"), "RATE = 2");

    let runs = work.setup.store.list_task_runs(&work.task.id).await;
    let run = &runs.unwrap()[0];
    assert!(three
        .iter()
        .all(|c| (c.attempt, &c.run_id, &c.task_id) == (1, &run.id, &work.task.id)));
    assert!(three.is_sorted_by_key(|c| c.created_at));
    let folder = std::path::Path::new(&work.setup.project.root_path).to_owned();
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
    let branches = git(&folder, &["branch", "--format=%(refname:short)"]);
    assert_eq!(branches, "lodestone/tasks\nmain");
    work.go("three");
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert!(work.seen().await.is_empty(), "they went with its folder");
}

#[tokio::test]
async fn the_files_are_taken_only_while_no_tool_changes_them() {
    let work = Work::new(
        r#"
tool a Edit; echo a > invoice.txt; result a
tool b Bash; mkdir -p src; echo half > src/b.txt
wait_for middle
tool c Write; echo c > src/c.txt; result c
echo whole > src/b.txt; result b
wait_for quiet
"#,
    )
    .await;
    work.start().await;
    work.is_at("middle").await;
    // Long enough for one that would be wrong.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(work.seen().await.len(), 1, "only the start");
    work.go("middle");
    let seen = work.has(2).await;
    let files = vec!["invoice.txt", "src/b.txt", "src/c.txt"];
    let all = (Edit, Some("b"), Some("line-b"), files);
    assert_eq!(facts(&seen[1]), all);
    assert_eq!(work.read(&seen[1], "src/b.txt"), "whole");
    work.go("quiet");
    work.ended().await;
}

#[tokio::test]
async fn the_last_change_is_kept_also_when_the_session_was_cancelled_in_the_middle() {
    let work = Work::new(
        r#"
tool a Edit; echo a > invoice.txt; result a
wait_for one
tool b Bash; mkdir -p src; echo half > src/b.txt
wait_for never
"#,
    )
    .await;
    work.start().await;
    work.has(2).await;
    work.go("one");
    work.is_at("never").await;
    let cancelled = work.scheduler.cancel_task(&work.task.id, "Wrong file.");
    cancelled.await.unwrap();
    assert_eq!(work.ended().await.status, TaskStatus::NeedsHuman);
    let seen = work.has(3).await;
    let last = (Edit, Some("a"), Some("line-a"), vec!["src/b.txt"]);
    assert_eq!(facts(&seen[2]), last);
    assert_eq!(work.read(&seen[2], "src/b.txt"), "half");
}

#[tokio::test]
async fn a_change_right_before_the_end_is_kept() {
    // It is refused, so the task needs a person and its folder stays.
    let work = Work::new(
        "tool a Edit; echo a > invoice.txt; result a; tool b Bash; rm check.sh; result b",
    )
    .await;
    let mut settings = work.setup.project.settings.clone();
    settings.max_attempts = 1;
    let store = &work.setup.store;
    let id = &work.setup.project.id;
    store.update_project_settings(id, &settings).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::NeedsHuman);
    let seen = work.has(2).await;
    let last = (
        Edit,
        Some("b"),
        Some("line-b"),
        vec!["check.sh", "invoice.txt"],
    );
    assert_eq!(facts(&seen[1]), last);
}

#[tokio::test]
async fn the_next_attempt_has_a_start_of_its_own_and_a_fresh_folder_none_of_the_old() {
    let work = Work::new("tool a Edit; echo $RANDOM$RANDOM > invoice.txt; result a").await;
    write(work.setup.dir.path(), "refuse", "");
    let store = &work.setup.store;
    work.start().await;
    // The second attempt is accepted, so look at the rows and not at the folder.
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let all = store.list_checkpoints(&work.task.id).await.unwrap();
    let told: Vec<_> = all.iter().map(|c| (c.kind, c.attempt)).collect();
    assert_eq!(told, [(Start, 1), (Edit, 1), (Start, 2), (Edit, 2)]);
    assert!(all[2].files.is_empty(), "nothing changed between the two");
    assert_ne!(all[0].run_id, all[2].run_id);

    let work = Work::new("tool a Bash; echo a > invoice.txt; wait_for never").await;
    let store = &work.setup.store;
    work.start().await;
    work.is_at("never").await;
    let cancel = work.scheduler.cancel_task(&work.task.id, "");
    cancel.await.unwrap();
    work.ended().await;
    let old = work.has(2).await;
    assert_eq!(old[1].call, None, "no step has ended");
    work.scheduler.retry(&work.task.id, "").await.unwrap();
    assert!(work.seen().await.is_empty(), "it will start from nothing");
    work.plays("");
    work.start().await;
    work.ended().await;
    let new = store.list_checkpoints(&work.task.id).await.unwrap();
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].kind, Start);
    assert!(old.iter().all(|c| c.id != new[0].id));
}

#[tokio::test]
async fn a_session_that_goes_on_has_a_new_start_only_when_somebody_changed_the_files() {
    let session = r#"
case "$*" in *--resume*) ;; *)
tool a Edit; echo a > invoice.txt; result a
until_paused ;;
esac
tool b Bash; result b
wait_for two
"#;
    for by_hand in [false, true] {
        let work = Work::new(session).await;
        work.start().await;
        work.has(2).await;
        let id = &work.task.id;
        work.scheduler.pause_task(id).await.unwrap();
        assert_eq!(work.ended().await.status, TaskStatus::Paused);
        assert_eq!(work.seen().await.len(), 2, "a paused task still has them");
        if by_hand {
            write(&work.folder(), "src/mine.md", "by hand\n");
        }
        work.scheduler.resume_task(id).await.unwrap();
        assert_eq!(work.seen().await.len(), 2, "also when it is about to go on");
        work.start().await;
        work.is_at("two").await;
        let seen = work.has(if by_hand { 3 } else { 2 }).await;
        if by_hand {
            let start = (Start, None, Some("line-a"), vec!["src/mine.md"]);
            assert_eq!(facts(&seen[2]), start);
        }
        work.go("two");
        work.ended().await;
    }
}

#[tokio::test]
async fn files_that_cannot_be_read_do_not_stop_the_session() {
    let work = Work::new(
        r#"
tool a Bash; mkdir -p src; echo a > src/a.txt; chmod 000 src/a.txt; result a
wait_for one
tool b Bash; rm -f src/a.txt; echo b > src/b.txt; result b
wait_for two
"#,
    )
    .await;
    work.start().await;
    work.is_at("one").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(work.seen().await.len(), 1);
    work.go("one");
    let seen = work.has(2).await;
    let b = (Edit, Some("b"), Some("line-b"), vec!["src/b.txt"]);
    assert_eq!(facts(&seen[1]), b);
    work.go("two");
    let done = work.ended().await;
    assert_eq!(done.status, TaskStatus::Done, "{done:?}");
    let runs = work
        .setup
        .store
        .list_task_runs(&work.task.id)
        .await
        .unwrap();
    assert_eq!(
        runs.iter().filter(|r| r.kind == RunKind::Execute).count(),
        1
    );
}
