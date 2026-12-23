//! What can go wrong around a change set: Lodestone is killed, a test leaves things behind, the user goes on elsewhere.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::time::Duration;

use common::changes::{does, Three};
use common::{git, write, LIMIT};
use lodestone_domain::changes::together::{Together, TogetherOutcome};
use lodestone_domain::{Project, ReviewedWork, TaskStatus, WorkVerdict};
use lodestone_git::{Git, PlanBranch, Vcs};
use lodestone_orchestrator::recover::recover;
use lodestone_orchestrator::run::TaskError;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::FakeRunner;
use lodestone_store::{Move, NewProject};

async fn contract(t: &Three, project: &Project, line: &str) {
    let mut settings = project.settings.clone();
    settings.verify.contract = Some(line.into());
    let changed = t.store().update_project_settings(&project.id, &settings);
    changed.await.expect("the test can be set up");
}

async fn check(t: &Three) -> Result<Together, TaskError> {
    let data = t.setup.dir.path();
    t.scheduler
        .check_together(&Git, data, &t.change.id, LIMIT, || {})
        .await
}

async fn is_checked(t: &Three, limit: Duration) -> bool {
    let looks = async {
        loop {
            let report = t
                .store()
                .get_together(&t.change.id)
                .await
                .expect("the test can go on");
            if report.is_some() && !t.scheduler.checks_together(&t.change.id).await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(limit, looks).await.is_ok()
}

async fn finished() -> Three {
    let t = Three::new().await;
    done(&t).await;
    t
}

async fn done(t: &Three) {
    let runner = FakeRunner::answering(does(&Default::default()));
    t.start(&runner).await.expect("it starts");
    assert!(is_checked(t, Duration::from_secs(30)).await);
}

fn trees(project: &Project) -> String {
    git(Path::new(&project.root_path), &["worktree", "list"])
}

/// Lodestone is killed while the contract tests run, and starts again.
#[tokio::test]
async fn a_killed_check_leaves_nothing_in_the_users_repositories() {
    let mut t = finished().await;
    contract(&t, &t.web, "touch ../here; sleep 60").await;
    let (scheduler, data) = (t.scheduler.clone(), t.setup.dir.path().to_owned());
    let id = t.change.id.clone();
    let home = data.join("together").join(&id);
    let killed = tokio::spawn(async move {
        let made = scheduler.check_together(&Git, &data, &id, LIMIT, || {});
        made.await.map(|_| ())
    });
    while !home.join("here").exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    killed.abort();
    let _ = killed.await;
    t.scheduler = Scheduler::new(t.store().clone());
    recover(t.store(), &Git, t.setup.dir.path()).await.unwrap();
    let left = trees(&t.lib);
    assert!(!left.contains("/together/"), "after the restart:\n{left}");
    assert!(!home.exists());
}

/// What a project builds can be protected against writing, like Go's modules or a test's own files.
#[tokio::test]
async fn a_read_only_folder_does_not_end_all_later_checks() {
    let t = finished().await;
    let line = "mkdir -p out && touch out/x && chmod 555 out";
    contract(&t, &t.web, line).await;
    let first = check(&t).await.unwrap();
    assert_eq!(first.outcome(), TogetherOutcome::Passed, "{first:?}");
    contract(&t, &t.web, "true").await;
    let second = check(&t).await.unwrap();
    // So that the test's folder can be removed.
    let together = t.setup.dir.path().join("together");
    let _ = std::process::Command::new("chmod")
        .args(["-R", "u+w"])
        .arg(together)
        .status();
    assert_eq!(
        second.outcome(),
        TogetherOutcome::Passed,
        "{:?}",
        second.problem
    );
    assert!(!trees(&t.web).contains("/together/"), "{}", trees(&t.web));
}

/// The user goes on in a project that was left out: the old report is about other files.
#[tokio::test]
async fn a_report_is_not_for_a_project_that_moved_on() {
    let t = Three::new().await;
    let lib = t.task_in(&t.lib).await;
    let skipped = t.scheduler.skip(&Git, t.setup.dir.path(), &lib.id).await;
    skipped.unwrap();
    contract(&t, &t.web, "grep -qx total ../shared-lib/invoice.txt").await;
    done(&t).await;
    let report = t.store().get_together(&t.change.id).await.unwrap().unwrap();
    assert_eq!(report.outcome(), TogetherOutcome::Passed, "{report:?}");

    let root = Path::new(&t.lib.root_path);
    write(root, "invoice.txt", "somethingElse\n");
    git(root, &["commit", "--quiet", "-am", "Own work"]);
    let shown = t.scheduler.last_together(&Git, &t.change.id).await;
    let still_shown = shown.unwrap().is_some();
    let now = check(&t).await.unwrap().outcome();
    assert_eq!(now, TogetherOutcome::Failed);
    assert!(!still_shown, "\"Passed\" is still shown, and it is {now:?}");
}

/// Two projects whose names give the same variable.
#[tokio::test]
async fn projects_with_like_names_are_not_taken_for_each_other() {
    let t = finished().await;
    let store = t.store();
    let root = t.setup.dir.path().join("old").join("shared-lib");
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "invoice.txt", "the other one\n");
    git(&root, &["init", "--quiet", "--initial-branch=main"]);
    git(&root, &["config", "user.name", "A"]);
    git(&root, &["config", "user.email", "a@acme.example"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "First"]);
    let twin = NewProject {
        workspace_id: t.lib.workspace_id.clone(),
        name: "shared.lib".into(),
        root_path: root.display().to_string(),
        stack_hint: String::new(),
        settings: Default::default(),
    };
    let twin = store.create_project(&twin).await.unwrap();
    store.trust_project(&twin.id).await.unwrap();
    let ids = [&t.lib, &t.web, &twin].map(|p| p.id.clone());
    let change = store
        .create_change_set(&t.lib.workspace_id, "Again", &ids)
        .await
        .unwrap();
    let part = |id: &String| lodestone_domain::PlannedChange {
        project_id: id.clone(),
        why: String::new(),
        plan: t.change.parts[0].plan.clone(),
    };
    let plan = lodestone_domain::ChangePlan {
        title: "Again".into(),
        contract: "x".into(),
        parts: ids.iter().map(part).collect(),
    };
    let change = store.save_change_plan(&change.id, &plan).await.unwrap();
    let change = store
        .approve_change_set(&change.id, change.version)
        .await
        .unwrap();
    for task in change.parts.iter().filter_map(|p| p.task.as_ref()) {
        let skipped = t.scheduler.skip(&Git, t.setup.dir.path(), &task.id).await;
        skipped.unwrap();
    }
    let line = "grep -qx total \"$LODESTONE_PROJECT_SHARED_LIB/invoice.txt\"";
    contract(&t, &t.web, line).await;
    let made = t
        .scheduler
        .check_together(&Git, t.setup.dir.path(), &change.id, LIMIT, || {});
    let made = made.await.unwrap();
    // Either the right folder, or no claim at all. Not the folder of another project.
    assert_ne!(made.outcome(), TogetherOutcome::Failed, "{made:?}");
}

/// Lodestone is killed after git moved the branch and before that was noted.
#[tokio::test]
async fn a_rollback_that_was_cut_off_is_finished_or_undone() {
    let t = finished().await;
    let task = t.task_in(&t.web).await;
    let commit = task.commit_sha.clone().unwrap();
    let branch = t.branch().await;
    let root = Path::new(&t.web.root_path);
    let own = PlanBranch::new(&branch).unwrap();
    let begun = Some(Move::RollBack);
    let noted = t.store().note_move(&t.change.id, &task.id, begun).await;
    noted.unwrap();
    Git.take_back(root, &own, &commit, &task.id).await.unwrap();
    recover(t.store(), &Git, t.setup.dir.path()).await.unwrap();

    let work = ReviewedWork {
        project_id: t.web.id.clone(),
        commit: commit.clone(),
    };
    let approved = t.store().approve_work(&t.change.id, &[work]).await;
    let part = approved.ok().and_then(|c| {
        let mut parts = c.parts.into_iter();
        parts.find(|p| p.project_id == t.web.id)?.verdict
    });
    let on_branch = git(root, &["rev-parse", &branch]) == commit;
    assert!(
        part != Some(WorkVerdict::Approved) || on_branch,
        "approved, but \"git merge {branch}\" brings nothing: the commit is on no branch"
    );
}

/// The same for the way back. While git refuses, the decision stays open and nobody can approve.
#[tokio::test]
async fn an_undo_that_was_cut_off_is_finished_as_soon_as_git_allows_it() {
    let t = finished().await;
    let task = t.task_in(&t.web).await;
    let work = ReviewedWork {
        project_id: t.web.id.clone(),
        commit: task.commit_sha.clone().unwrap(),
    };
    let (id, root) = (&t.change.id, Path::new(&t.web.root_path));
    t.scheduler.roll_back(&Git, id, &work).await.unwrap();
    let begun = Some(Move::BringBack);
    t.store().note_move(id, &task.id, begun).await.unwrap();

    let branch = t.branch().await;
    git(root, &["checkout", "--quiet", &branch]);
    recover(t.store(), &Git, t.setup.dir.path()).await.unwrap();
    assert_eq!(t.task_in(&t.web).await.status, TaskStatus::Skipped);
    let approved = t
        .store()
        .approve_work(id, std::slice::from_ref(&work))
        .await;
    assert!(approved.is_err());

    git(root, &["checkout", "--quiet", "main"]);
    recover(t.store(), &Git, t.setup.dir.path()).await.unwrap();
    assert_eq!(t.task_in(&t.web).await.status, TaskStatus::Done);
    assert_eq!(git(root, &["rev-parse", &branch]), work.commit);
    assert!(t.store().approve_work(id, &[work]).await.is_ok());
}

/// The user starts the projects one by one, as the text after approving says.
#[tokio::test]
async fn projects_that_were_started_one_by_one_are_checked_together_too() {
    let t = Three::new().await;
    let runner = FakeRunner::answering(does(&Default::default()));
    for project in [&t.lib, &t.billing, &t.web] {
        let start = t.scheduler.start(t.tasks(&runner), &project.id, |_| {});
        start.await.unwrap();
        t.ended(project).await;
        assert_eq!(t.task_in(project).await.status, TaskStatus::Done);
    }
    let checked = is_checked(&t, Duration::from_secs(5)).await;
    assert!(checked, "all tasks are over, and nobody checks");
}

/// The user deletes one project while all are checked. These are the steps of `project_delete` for this.
#[tokio::test]
async fn deleting_a_project_ends_the_check_that_runs_in_it() {
    let t = finished().await;
    contract(&t, &t.web, "sleep 8").await;
    let deleted = async {
        while !t.scheduler.checks_together(&t.change.id).await {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        t.scheduler.stop(&t.web.id).await.unwrap();
        assert!(t.scheduler.wait(&t.web.id, LIMIT).await);
        let ended = t.scheduler.end_checks(&t.web.id, LIMIT).await.unwrap();
        assert_eq!(ended.as_ref(), Some(&vec![t.change.id.clone()]));
        t.store().delete_project(&t.web.id).await.unwrap();
        t.scheduler.look_again().await;
        let (data, id) = (t.setup.dir.path(), &t.change.id);
        let again = t
            .scheduler
            .check_change_when_over(&Git, data, id, LIMIT, || {});
        assert!(again.await.unwrap(), "the two that are left are checked");
        tokio::time::sleep(Duration::from_secs(2)).await;
        t.scheduler.checks_together(&t.change.id).await
    };
    let (_, goes_on) = tokio::join!(check(&t), deleted);
    let report = t.store().get_together(&t.change.id).await.unwrap().unwrap();
    let commits = t.store().change_commits(&t.change.id).await.unwrap();
    assert!(
        !goes_on && report.is_for(&commits),
        "its commands go on: {goes_on}; the two that are left have a report: {}",
        report.is_for(&commits)
    );
}

/// "Nothing is started", says approving. One project happens to work on a task of its own at that moment.
#[tokio::test]
async fn approving_starts_nothing_in_a_project_that_is_at_work() {
    let t = finished().await;
    let store = t.store();
    let ids: Vec<_> = t
        .change
        .parts
        .iter()
        .map(|p| p.project_id.clone())
        .collect();
    let own = lodestone_store::NewTask {
        project_id: t.lib.id.clone(),
        title: "Own work".into(),
        scope_paths: vec!["invoice.txt".into()],
        acceptance_criteria: vec!["It is there".into()],
        ..Default::default()
    };
    store.create_task(&own).await.unwrap();
    let good = does(&Default::default());
    let slow = FakeRunner::answering(move |spec| good(spec).with_delay(Duration::from_secs(1)));
    let start = t.scheduler.start(t.tasks(&slow), &t.lib.id, |_| {});
    start.await.unwrap();

    let change = store.create_change_set(&t.lib.workspace_id, "Again", &ids);
    let change = change.await.unwrap();
    let parts = t.change.parts.iter();
    let plan = lodestone_domain::ChangePlan {
        title: "Again".into(),
        contract: "x".into(),
        parts: parts
            .map(|p| lodestone_domain::PlannedChange {
                project_id: p.project_id.clone(),
                why: String::new(),
                plan: p.plan.clone(),
            })
            .collect(),
    };
    let change = store.save_change_plan(&change.id, &plan).await.unwrap();
    let change = store.approve_change_set(&change.id, change.version).await;
    let change = change.unwrap();
    assert_eq!(change.started_at, None);
    t.ended(&t.lib).await;
    let part = change.parts.iter().find(|p| p.project_id == t.lib.id);
    let task = &part.unwrap().task.as_ref().unwrap().id;
    let runs = store.list_task_runs(task).await.unwrap().len();
    assert_eq!(
        runs, 0,
        "nobody started it, and it had {runs} runs of Claude Code"
    );
}

/// What a contract test left of git in its folder.
#[tokio::test]
async fn git_things_of_a_contract_test_leave_nothing_in_the_users_repository() {
    let mut left = Vec::new();
    for line in [
        "touch \"$(git rev-parse --git-path index.lock)\"",
        "git init -q inner && touch inner/a",
    ] {
        let t = finished().await;
        let root = Path::new(&t.web.root_path);
        let state = || git(root, &["for-each-ref"]) + "\n" + &trees(&t.web);
        let before = state();
        contract(&t, &t.web, line).await;
        check(&t).await.unwrap();
        let after = state();
        let new = after.lines().filter(|l| !before.contains(l.trim()));
        left.extend(new.map(ToOwned::to_owned));
    }
    assert!(left.is_empty(), "{left:#?}");
}
