//! Whether Claude Code asks the guard is seen before a session starts, and not believed.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};

use common::{review, works, write, write_program, Setup};
use lodestone_domain::TaskStatus;
use lodestone_git::Git;
use lodestone_orchestrator::guard::Programs;
use lodestone_orchestrator::proof::{Proof, Unguarded};
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::discovery::find_claude;
use lodestone_runner::fake::FakeRunner;

/// A faked Claude Code that notes each start in `starts`, beside it.
fn claude(folder: &Path, version: &str, body: &str) -> PathBuf {
    let path = folder.join("claude");
    let starts = folder.join("starts").display().to_string();
    let text = format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo '{version} (Claude Code)'; exit; fi\n\
         echo started >> '{starts}'\n{body}\n"
    );
    write_program(&path, &text);
    path
}

fn small(how: &str) -> String {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/small_claude.py"
    );
    format!("exec python3 '{script}' {how} \"$@\"")
}

fn starts(folder: &Path) -> usize {
    let noted = std::fs::read_to_string(folder.join("starts"));
    noted.unwrap_or_default().lines().count()
}

fn programs() -> Programs {
    Programs::find().expect("`cargo build -p lodestone-hook -p lodestone-mcp-server` was run")
}

#[tokio::test]
async fn a_claude_code_that_asks_is_tried_once_for_each_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = claude(dir.path(), "2.1.1", &small("asks"));
    let proof = Proof::default();
    proof.require(&path, &programs()).await.unwrap();
    proof.clone().require(&path, &programs()).await.unwrap();
    assert_eq!(starts(dir.path()), 1);
    // It updates itself while Lodestone is open.
    claude(dir.path(), "2.1.2", &small("asks"));
    proof.require(&path, &programs()).await.unwrap();
    assert_eq!(starts(dir.path()), 2);
}

#[tokio::test]
async fn every_session_asks_for_the_behaviour_with_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let path = claude(dir.path(), "3.0.0", &small("bare"));
    Proof::default().require(&path, &programs()).await.unwrap();
}

#[tokio::test]
async fn a_claude_code_that_does_not_ask_is_found_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = claude(dir.path(), "2.1.1", &small("asks"));
    let proof = Proof::default();
    proof.require(&path, &programs()).await.unwrap();
    claude(dir.path(), "2.2.0", &small("ignores"));
    for _ in 0..2 {
        let found = proof.require(&path, &programs()).await.unwrap_err();
        assert!(matches!(found, Unguarded::NotAsked { .. }), "{found:?}");
        assert!(found.to_string().contains("Claude Code 2.2.0"), "{found}");
    }
    assert_eq!(starts(dir.path()), 3);
}

#[tokio::test]
async fn what_cannot_be_seen_counts_as_not_guarded() {
    let dir = tempfile::tempdir().unwrap();
    let path = claude(dir.path(), "2.1.1", "echo 'it broke' >&2; exit 3");
    let found = Proof::default().require(&path, &programs()).await;
    let found = found.unwrap_err();
    assert!(matches!(found, Unguarded::Unclear(_)), "{found:?}");
    assert!(found.to_string().contains("it broke"), "{found}");
    let gone = dir.path().join("gone");
    let found = Proof::default().require(&gone, &programs()).await;
    assert!(matches!(found.unwrap_err(), Unguarded::Unclear(_)));
}

#[tokio::test]
async fn no_session_starts_without_the_proof() {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.unwrap();
    let task = setup.task().await;
    let session = works(|p| write(p, "invoice.txt", "total, rate\n"));
    let runner = FakeRunner::new([session, review(true, "Yes.")]);
    let path = claude(setup.dir.path(), "2.2.0", &small("ignores"));
    let all = TaskLoop::new(setup.planner(&runner), Git)
        .guarded(programs())
        .proved(path, Proof::default());
    let refused = all.run(&task.id, &Stop::default(), |_| {}).await;
    assert!(matches!(refused, Err(TaskError::Unguarded(_))));
    assert!(runner.specs().is_empty());
    let now = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!(now, task, "it is as it was");
    assert!(!setup.dir.path().join("worktrees").exists());

    claude(setup.dir.path(), "2.2.1", &small("asks"));
    let done = all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
}

/// Spends nothing and needs no sign-in:
/// `cargo test -p lodestone-orchestrator --test proof_test -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "runs the real Claude Code"]
async fn real_claude_asks_the_guard() {
    let path = find_claude(None).expect("claude is installed");
    let began = std::time::Instant::now();
    Proof::default().require(&path, &programs()).await.unwrap();
    println!("It asks. That took {:?}.", began.elapsed());
}
