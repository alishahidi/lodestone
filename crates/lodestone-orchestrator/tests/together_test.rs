//! All projects of a change set checked together, side by side. Claude Code is faked, git and the commands are real.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::time::Duration;

use common::changes::{does, Three};
use common::{changed, git, LIMIT};
use lodestone_domain::changes::together::{Together, TogetherOutcome};
use lodestone_domain::verify::{CheckKind, CheckStatus};
use lodestone_domain::{Project, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::run::TaskError;
use lodestone_runner::fake::FakeRunner;

/// Gives a project its own commands for building and for the contract.
async fn runs(t: &Three, project: &Project, build: Option<&str>, contract: Option<&str>) {
    let mut settings = project.settings.clone();
    settings.verify.build = build.map(Into::into);
    settings.verify.contract = contract.map(Into::into);
    let changed = t.store().update_project_settings(&project.id, &settings);
    changed.await.expect("the test can be set up");
}

/// Does all three tasks, and waits for the check that follows by itself.
async fn done_and_checked(t: &Three) -> Together {
    let runner = FakeRunner::answering(does(&Default::default()));
    t.start(&runner).await.expect("it starts");
    checked(t).await
}

async fn checked(t: &Three) -> Together {
    for _ in 0..2_000 {
        let report = t.store().get_together(&t.change.id).await;
        let report = report.expect("the report can be read");
        if let Some(report) = report {
            let over = !t.scheduler.checks_together(&t.change.id).await;
            if over {
                return report;
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the projects were not checked together");
}

async fn check(t: &Three) -> Result<Together, TaskError> {
    let data = t.setup.dir.path().to_path_buf();
    let made = t
        .scheduler
        .check_together(&Git, &data, &t.change.id, LIMIT, || {});
    made.await
}

/// Nothing of the check stays: no folder, and no worktree in any project.
fn nothing_is_left(t: &Three) {
    assert!(!t
        .setup
        .dir
        .path()
        .to_path_buf()
        .join("together")
        .join(&t.change.id)
        .exists());
    for project in [&t.lib, &t.billing, &t.web] {
        let root = Path::new(&project.root_path);
        let trees = git(root, &["worktree", "list", "--porcelain"]);
        assert!(!trees.contains("/together/"), "{trees}");
        assert_eq!(changed(root), "invoice.txt", "only the work itself");
    }
}

/// Finds the library beside its own folder, and by its variable.
const FITS: &str = "grep -q totalMinor ../shared-lib/invoice.txt && \
                    grep -q totalMinor \"$LODESTONE_PROJECT_SHARED_LIB/invoice.txt\"";

#[tokio::test]
async fn contract_tests_see_the_changes_of_all_projects() {
    let t = Three::new().await;
    runs(&t, &t.lib, Some("echo built > built.txt"), None).await;
    let contract = format!("{FITS} && test -f ../shared-lib/built.txt");
    runs(&t, &t.web, None, Some(&contract)).await;
    let report = done_and_checked(&t).await;
    assert_eq!(report.outcome(), TogetherOutcome::Passed, "{report:?}");
    let ids: Vec<_> = report.parts.iter().map(|p| p.project_id.clone()).collect();
    assert_eq!(ids[0], t.lib.id);
    assert!(report.parts.iter().all(|p| p.commit.is_some()));
    let commits = t.store().change_commits(&t.change.id).await.unwrap();
    assert!(report.is_for(&commits));
    nothing_is_left(&t);
}

#[tokio::test]
async fn projects_that_do_not_fit_together_are_found_out() {
    let t = Three::new().await;
    let contract = "echo 'amount is missing'; exit 1";
    runs(&t, &t.web, None, Some(contract)).await;
    let report = done_and_checked(&t).await;
    assert_eq!(report.outcome(), TogetherOutcome::Failed);
    let failed = report.parts.iter().flat_map(|p| &p.checks);
    let failed: Vec<_> = failed.filter(|c| c.status == CheckStatus::Failed).collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].output.as_deref(), Some("amount is missing"));
    nothing_is_left(&t);

    // The user can look again after they changed something on their computer.
    runs(&t, &t.web, None, Some(FITS)).await;
    assert_eq!(check(&t).await.unwrap().outcome(), TogetherOutcome::Passed);
}

#[tokio::test]
async fn without_contract_tests_nothing_is_claimed_and_nothing_is_built() {
    let t = Three::new().await;
    let mark = t.setup.dir.path().join("built");
    let report = done_and_checked(&t).await;
    assert_eq!(report.outcome(), TogetherOutcome::NoTests);
    let build = format!("touch '{}'", mark.display());
    runs(&t, &t.lib, Some(&build), None).await;
    assert_eq!(check(&t).await.unwrap().outcome(), TogetherOutcome::NoTests);
    assert!(!mark.exists());
}

#[tokio::test]
async fn a_project_that_was_left_out_is_there_as_the_user_has_it() {
    let t = Three::new().await;
    runs(&t, &t.web, None, Some(FITS)).await;
    let lib = t.task_in(&t.lib).await;
    let skipped = t.scheduler.skip(&Git, t.setup.dir.path(), &lib.id).await;
    assert_eq!(skipped.unwrap().status, TaskStatus::Skipped);
    let report = done_and_checked(&t).await;
    assert_eq!(report.outcome(), TogetherOutcome::Failed, "{report:?}");
    assert_eq!(report.parts[0].commit, None);
}

#[tokio::test]
async fn a_build_that_fails_stops_the_contract_tests() {
    let t = Three::new().await;
    runs(&t, &t.web, None, Some("true")).await;
    let first = done_and_checked(&t).await;
    assert_eq!(first.outcome(), TogetherOutcome::Passed);
    runs(&t, &t.lib, Some("exit 3"), None).await;
    let report = check(&t).await.unwrap();
    assert_eq!(report.outcome(), TogetherOutcome::Failed);
    let web = report.parts.iter().find(|p| p.project_id == t.web.id);
    let contract = web.unwrap().checks.last().unwrap();
    assert_eq!(contract.kind, CheckKind::Contract);
    assert_eq!(contract.status, CheckStatus::Skipped);
    assert!(contract.detail.contains("shared-lib"), "{contract:?}");
}

#[tokio::test]
async fn it_waits_for_the_last_task_and_runs_once_at_a_time() {
    let t = Three::new().await;
    let early = check(&t).await;
    assert!(matches!(early, Err(TaskError::NotReady(_))));
    let first = done_and_checked(&t).await;
    runs(&t, &t.web, None, Some("sleep 60")).await;
    let begun = async {
        while !t.scheduler.checks_together(&t.change.id).await {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let twice = check(&t).await;
        assert!(matches!(twice, Err(TaskError::NotReady(_))));
        // The app closes: the commands end, and the last report stays.
        assert!(t.scheduler.shut_down(Duration::from_secs(10)).await);
    };
    let (stopped, ()) = tokio::join!(check(&t), begun);
    assert!(matches!(stopped, Err(TaskError::Run(_))));
    let kept = t.store().get_together(&t.change.id).await.unwrap();
    assert_eq!(kept, Some(first));
    nothing_is_left(&t);
}
