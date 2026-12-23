//! The verifier on a real worktree, with a fake reviewer.
#![cfg(unix)]

mod common;

use common::{ends_with, git, review, write, Setup, LIMIT};
use lodestone_domain::verify::{CheckKind, CheckStatus, Report};
use lodestone_git::{Git, Vcs, Worktree};
use lodestone_orchestrator::stop::Stop;
use lodestone_orchestrator::verify::{verify, Before, Work};
use lodestone_planner::run::PlanningError;
use lodestone_runner::fake::FakeRunner;
use serde_json::json;
use CheckKind::*;
use CheckStatus::*;

/// Looks at the project, lets `work` change the worktree, and verifies that.
async fn verified(
    setup: &Setup,
    runner: &FakeRunner,
    work: impl FnOnce(&std::path::Path),
) -> Result<Report, PlanningError> {
    let task = setup.task().await;
    let head = git(setup.root(), &["rev-parse", "HEAD"]);
    let path = setup.worktree();
    let tree: Worktree = Git
        .add_worktree(setup.root(), &path, &head)
        .await
        .expect("git works");
    let before = Before::look(&setup.project, &path, false, Vec::new(), LIMIT).await;
    work(&path);
    let changes = Git.collect(&tree).await.expect("git works");
    let patch = Git.diff(&tree).await.expect("git works");
    let work = Work {
        project: &setup.project,
        task: &task,
        tree: &tree,
        changes: &changes,
        patch: &patch,
        links: "",
        messages: "",
        rules: "",
    };
    verify(
        &setup.planner(runner),
        work,
        &before,
        LIMIT,
        &Stop::default(),
        |_| {},
    )
    .await
    .map_err(|e| e.why)
}

fn statuses(report: &Report) -> Vec<(CheckKind, CheckStatus)> {
    report.checks.iter().map(|c| (c.kind, c.status)).collect()
}

#[tokio::test]
async fn work_that_is_right_passes_every_check() {
    let setup = Setup::new().await;
    let runner = FakeRunner::new([review(true, "invoice.txt names it.")]);
    let report = verified(&setup, &runner, |p| {
        write(p, "invoice.txt", "total, rate\n")
    })
    .await
    .unwrap();
    assert!(report.passed(), "{report:?}");
    assert_eq!(
        statuses(&report),
        [
            (Scope, Passed),
            (Build, Skipped),
            (Test, Passed),
            (Lint, Skipped),
            (Review, Passed)
        ]
    );
    let prompt = &runner.specs()[0].prompt;
    for part in [
        "+total, rate",
        "Tests: passed",
        "1. The file names the rate",
    ] {
        assert!(prompt.contains(part), "{part}");
    }
}

#[tokio::test]
async fn every_problem_is_told_at_once_and_no_tokens_are_spent_on_a_review() {
    let setup = Setup::new().await;
    let runner = FakeRunner::default();
    let report = verified(&setup, &runner, |p| write(p, "broken", "x"))
        .await
        .unwrap();
    assert!(!report.passed());
    let problems = report.problems();
    assert!(problems.contains("broken is outside"), "{problems}");
    assert!(problems.contains("broken is there"), "{problems}");
    assert!(runner.specs().is_empty());
}

#[tokio::test]
async fn a_criterion_that_is_not_met_fails_the_work() {
    let setup = Setup::new().await;
    let runner = FakeRunner::new([review(false, "No rate in invoice.txt.")]);
    let report = verified(&setup, &runner, |p| write(p, "invoice.txt", "total!\n"))
        .await
        .unwrap();
    assert!(!report.passed());
    assert!(report
        .problems()
        .contains("1. not met: No rate in invoice.txt."));
    assert_eq!(report.reason(), "Acceptance review: 0 of 1 criteria met.");
}

#[tokio::test]
async fn a_review_that_cannot_be_made_is_not_a_verdict() {
    let setup = Setup::new().await;
    let signed_out = json!({"subtype": "success", "is_error": true, "result": "Not signed in"});
    let runner = FakeRunner::new([ends_with(signed_out)]);
    let work = |p: &std::path::Path| write(p, "invoice.txt", "rate\n");
    let error = verified(&setup, &runner, work).await.unwrap_err();
    assert!(error.to_string().contains("Not signed in"));
}

#[tokio::test]
async fn a_task_cannot_get_rid_of_a_check() {
    let mut setup = Setup::new().await;
    // Nothing chosen: the command is found in `package.json`, which the task then deletes.
    setup.project.settings.verify = Default::default();
    let package = r#"{"scripts": {"test": "sh check.sh"}}"#;
    write(setup.root(), "package.json", package);
    git(setup.root(), &["add", "."]);
    git(setup.root(), &["commit", "--quiet", "-m", "Package"]);
    let report = verified(&setup, &FakeRunner::default(), |p| {
        std::fs::remove_file(p.join("package.json")).unwrap();
    })
    .await
    .unwrap();
    let test = report.checks.iter().find(|c| c.kind == Test).unwrap();
    assert!(test.detail.contains("npm run test"), "{test:?}");
    assert_ne!(test.status, Passed);
}

#[tokio::test]
async fn what_was_broken_before_is_said() {
    let mut setup = Setup::new().await;
    setup.project.settings.verify.lint = Some("echo old; exit 1".into());
    write(setup.root(), "broken", "x");
    git(setup.root(), &["add", "."]);
    git(setup.root(), &["commit", "--quiet", "-m", "Broken"]);
    let runner = FakeRunner::default();
    let report = verified(&setup, &runner, |p| write(p, "invoice.txt", "rate\n"))
        .await
        .unwrap();
    let find = |kind| report.checks.iter().find(|c| c.kind == kind).unwrap();
    assert_eq!(find(Lint).status, Skipped);
    assert_eq!(find(Test).status, Failed);
    assert!(find(Test)
        .detail
        .contains("It failed before this task too."));

    // Repairing it is a task like any other.
    let runner = FakeRunner::new([review(true, "Gone.")]);
    let report = verified(&setup, &runner, |p| {
        write(p, "invoice.txt", "rate\n");
        write(p, "check.sh", "true\n");
    })
    .await
    .unwrap();
    // Only the scope is wrong now: `check.sh` is not the task's.
    assert_eq!(report.problems().matches("outside").count(), 1);
    assert!(!report.problems().contains("Tests"));
}

#[tokio::test]
async fn a_missing_tool_is_known_before_any_work() {
    let mut setup = Setup::new().await;
    setup.project.settings.verify.build = Some("no-such-program-here".into());
    let before = Before::look(&setup.project, setup.root(), false, Vec::new(), LIMIT).await;
    assert!(before.problem().unwrap().detail.contains("not installed"));
    // The tests are known to pass there: they are not run again.
    setup.project.settings.verify.build = Some("true".into());
    let known = Before::look(&setup.project, setup.root(), true, Vec::new(), LIMIT).await;
    let kinds: Vec<_> = known.checks.iter().map(|c| c.kind).collect();
    assert!(kinds == [Build] && known.commands.len() == 2);
}
