//! The design review of a task with the tag `ui`. Claude Code is faked, git and the project's commands are real.
#![cfg(unix)]

mod common;

use common::{ends_with, git, review, works, write, Setup, LIMIT};
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::{BudgetScope, RunKind, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::NewTask;
use serde_json::json;

async fn trusted() -> Setup {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.expect("the test can be set up");
    setup
}

async fn screen(setup: &Setup, tag: &str) -> Task {
    let new = NewTask {
        project_id: setup.project.id.clone(),
        title: "Show the rate".into(),
        tags: vec![tag.into()],
        scope_paths: vec!["invoice.txt".into()],
        acceptance_criteria: vec!["The file names the rate".into()],
        ..Default::default()
    };
    let made = setup.store.create_task(&new).await;
    made.expect("the test can be set up")
}

fn builds(text: &'static str) -> FakeScript {
    works(move |p| write(p, "invoice.txt", text))
}

/// A reviewer of the design with findings of these weights.
fn designs(weights: &[&str]) -> FakeScript {
    let findings = weights.iter().map(|w| {
        json!({"weight": w, "place": "invoice.txt, the rate", "problem": "It has no label.",
            "fix": "Name it."})
    });
    let answer = json!({"findings": findings.collect::<Vec<_>>()});
    ends_with(json!({"subtype": "success", "is_error": false, "structured_output": answer}))
}

async fn run(setup: &Setup, runner: &FakeRunner, task: &Task) -> Task {
    let all = TaskLoop::new(setup.planner(runner), Git).with_limit(LIMIT);
    let done = all.run(&task.id, &Stop::default(), |_| {}).await;
    done.expect("it ends")
}

/// The design check of the newest attempt.
async fn check(setup: &Setup, task: &Task) -> Option<Check> {
    let runs = setup.store.list_task_runs(&task.id).await;
    let runs = runs.expect("the runs can be read");
    let work = runs.into_iter().find(|r| r.kind == RunKind::Execute)?;
    let mut checks = work.report?.checks.into_iter();
    checks.find(|c| c.kind == CheckKind::Design)
}

#[tokio::test]
async fn a_screen_gets_a_second_review_on_a_strong_model() {
    let setup = trusted().await;
    write(
        setup.root(),
        ".lodestone/docs/RULES.md",
        "Buttons are blue.",
    );
    let task = screen(&setup, "#UI").await;
    let runner = FakeRunner::new([
        builds("total, rate\n"),
        review(true, "Yes."),
        designs(&["could"]),
    ]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    let check = check(&setup, &task).await.unwrap();
    assert_eq!(check.status, CheckStatus::Passed);
    assert!(check.output.unwrap().contains("Could be better"));
    let spec = &runner.specs()[2];
    assert_eq!(spec.model.as_deref(), Some("opus"));
    assert_eq!(spec.tools, ["Read", "Glob", "Grep"]);
    assert_eq!(spec.setting_sources, [""]);
    for part in [
        "Show the rate",
        "Buttons are blue.",
        "- invoice.txt",
        "+total, rate",
    ] {
        assert!(spec.prompt.contains(part), "{part}");
    }
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    assert_eq!(runs[0].kind, RunKind::Review);
}

#[tokio::test]
async fn what_must_be_corrected_goes_back_into_the_task() {
    let setup = trusted().await;
    let task = screen(&setup, "ui").await;
    let runner = FakeRunner::new([
        builds("rate\n"),
        review(true, "Yes."),
        designs(&["must", "could"]),
        builds("rate: 2\n"),
        review(true, "Yes."),
        designs(&[]),
    ]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 2));
    let again = &runner.specs()[3].prompt;
    assert!(again.contains("Design review: 1 to correct"), "{again}");
    assert!(again.contains("It has no label. Instead: Name it."));
    let shown = git(setup.root(), &["show", "lodestone/tasks:invoice.txt"]);
    assert_eq!(shown, "rate: 2");
}

#[tokio::test]
async fn it_costs_nothing_when_it_is_not_needed() {
    let mut setup = trusted().await;
    // Another tag: nobody asks for a design.
    let task = screen(&setup, "api").await;
    let runner = FakeRunner::new([builds("a\n"), review(true, "Yes.")]);
    assert_eq!(run(&setup, &runner, &task).await.status, TaskStatus::Done);
    assert_eq!(check(&setup, &task).await, None);

    // The acceptance review comes first.
    let task = screen(&setup, "ui").await;
    let no = || [builds("b\n"), review(false, "No.")];
    let max = setup.project.settings.max_attempts as usize;
    let runner = FakeRunner::new((0..max).flat_map(|_| no()));
    let asked = run(&setup, &runner, &task).await;
    assert_eq!(asked.status, TaskStatus::NeedsHuman);
    let waits = check(&setup, &task).await.unwrap();
    assert_eq!(waits.status, CheckStatus::Skipped);

    // The user turned it off, and the report says so.
    let mut settings = setup.project.settings.clone();
    settings.design_review = false;
    let id = setup.project.id.clone();
    let project = setup.store.update_project_settings(&id, &settings).await;
    setup.project = project.unwrap();
    let task = screen(&setup, "ui").await;
    let runner = FakeRunner::new([builds("c\n"), review(true, "Yes.")]);
    assert_eq!(run(&setup, &runner, &task).await.status, TaskStatus::Done);
    let off = check(&setup, &task).await.unwrap();
    assert!(off.status == CheckStatus::Skipped && off.detail.contains("turned off"));
}

#[tokio::test]
async fn work_whose_design_was_not_reviewed_waits_for_it() {
    let setup = trusted().await;
    let task = screen(&setup, "ui").await;
    // The limit of the task is reached with the acceptance review.
    let limit = setup
        .store
        .set_limit(BudgetScope::Task, Some(&setup.project.id), Some(30));
    limit.await.unwrap();
    let runner = FakeRunner::new([builds("rate\n"), review(true, "Yes."), designs(&[])]);
    let waits = run(&setup, &runner, &task).await;
    assert_eq!(waits.status, TaskStatus::NeedsHuman, "{waits:?}");
    assert!(waits.status_reason.unwrap().contains("was not reviewed"));
    let made = check(&setup, &task).await.unwrap();
    assert_eq!(
        (made.status, made.detail.as_str()),
        (CheckStatus::Skipped, "was not made")
    );
    assert_eq!(runner.specs().len(), 2);
}
