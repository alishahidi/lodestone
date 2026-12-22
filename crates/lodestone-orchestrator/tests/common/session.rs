//! A project that is worked on by a small script instead of Claude Code. So files change between its
//! lines, as they do with the real one.

use std::path::PathBuf;
use std::time::Duration;

use lodestone_domain::{Checkpoint, Task};
use lodestone_git::Git;
use lodestone_orchestrator::checkpoints::checkpoints_of;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_planner::run::Planner;
use lodestone_runner::ClaudeRunner;

use super::{git, write, write_program, Setup, LIMIT};

/// What a session is made of: `tool id name parent`, `result id parent`, and `wait_for name`, which
/// waits until the test says that it may go on.
const START: &str = r##"#!/bin/bash
here=$(dirname "$0")
case "$*" in *--input-format*) read -r prompt ;; *) prompt=$(cat) ;; esac
end='"type":"result","subtype":"success","is_error":false,"session_id":"s","total_cost_usd":0.01,"usage":{"input_tokens":10,"output_tokens":5}'
case "$*" in *json-schema*)
  met=true; [ -e "$here/refuse" ] && met=false && rm "$here/refuse"
  # The review with this number, counted from 1.
  echo >> "$here/reviews"; [ -e "$here/refuse-$(wc -l < "$here/reviews")" ] && met=false
  echo "{$end,\"structured_output\":{\"criteria\":[{\"number\":1,\"met\":$met,\"reason\":\"Yes.\"}]}}"; exit ;;
esac
# What Lodestone asked for, in the order of the sessions.
echo >> "$here/sessions"; number=$(wc -l < "$here/sessions")
echo "$*" > "$here/args-$number"; echo "$prompt" > "$here/prompt-$number"
# A copy of a session has a name of its own.
name=s; case "$*" in *--fork-session*) name=copy ;; esac
end=${end/\"session_id\":\"s\"/\"session_id\":\"$name\"}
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
begins() { echo "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"$name\"}"; }
"##;

const END: &str = "\necho \"{$end,\\\"result\\\":\\\"Added the rate.\\\"}\"\n";

/// A project that is worked on by such a session.
pub struct Work {
    pub setup: Setup,
    pub scheduler: Scheduler,
    pub task: Task,
}

impl Work {
    pub async fn new(session: &str) -> Self {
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

    pub fn file(&self, name: &str) -> PathBuf {
        self.setup.dir.path().join(name)
    }

    /// What the next sessions do.
    pub fn plays(&self, session: &str) {
        self.plays_raw(&format!("begins\n{session}{END}"));
    }

    /// The same, for one that does not begin or end as it should.
    pub fn plays_raw(&self, session: &str) {
        write_program(&self.file("claude"), &format!("{START}{session}"));
    }

    pub async fn start(&self) {
        let runner = ClaudeRunner::new(self.file("claude"));
        let dir = self.setup.dir.path();
        let planner = Planner::new(runner, self.setup.store.clone(), dir);
        let tasks = TaskLoop::new(planner, Git).with_limit(LIMIT);
        let started = self.scheduler.start(tasks, &self.setup.project.id, |_| {});
        started.await.expect("it starts");
    }

    pub async fn ended(&self) -> Task {
        let project = &self.setup.project.id;
        let ended = self.scheduler.wait(project, Duration::from_secs(20));
        assert!(ended.await, "it ends");
        self.task().await
    }

    pub async fn task(&self) -> Task {
        let task = self.setup.store.get_task(&self.task.id).await;
        task.expect("the task is there")
    }

    pub fn folder(&self) -> PathBuf {
        let project = &self.setup.project.id;
        self.file("worktrees").join(project).join(&self.task.id)
    }

    /// The checkpoints as the user sees them.
    pub async fn seen(&self) -> Vec<Checkpoint> {
        let (store, dir) = (&self.setup.store, self.setup.dir.path());
        let seen = checkpoints_of(store, &Git, dir, &self.task().await).await;
        seen.expect("they can be read")
    }

    /// Waits until the session is at this place.
    pub async fn is_at(&self, place: &str) {
        self.until(|| self.file(&format!("at-{place}")).exists())
            .await;
    }

    pub async fn until(&self, so: impl Fn() -> bool) {
        for _ in 0..2000 {
            if so() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("it did not come so far");
    }

    /// Waits until there are this many checkpoints.
    pub async fn has(&self, count: usize) -> Vec<Checkpoint> {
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

    /// What a session was asked for: its arguments, and its first message as Claude Code gets it.
    pub fn asked(&self, number: usize) -> (String, String) {
        let read = |what: &str| std::fs::read_to_string(self.file(&format!("{what}-{number}")));
        let (args, prompt) = (read("args"), read("prompt"));
        (args.expect("it began"), prompt.expect("it began"))
    }

    pub fn go(&self, place: &str) {
        write(self.setup.dir.path(), &format!("go-{place}"), "");
    }

    /// The text of a file at a checkpoint.
    pub fn read(&self, checkpoint: &Checkpoint, file: &str) -> String {
        let what = format!("{}:{file}", checkpoint.commit_sha);
        git(&self.folder(), &["show", &what])
    }
}
