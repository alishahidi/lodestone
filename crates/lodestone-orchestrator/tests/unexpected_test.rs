//! What a session, the setup of a repository, or a person meanwhile can do to the work, and that none
//! of it loses work or lets wrong work through. The review of phase 6 found these.
#![cfg(unix)]
mod common;
use common::{git, review, works, write, Setup, LIMIT};
use lodestone_domain::{Task, TaskStatus, VerifyCommands};
use lodestone_git::Git;
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::RunSpec;
use lodestone_store::NewTask;
use std::time::Duration;

const BRANCH: &str = "lodestone/tasks";

async fn trusted(verify: Option<VerifyCommands>) -> Setup {
    let mut s = Setup::new().await;
    s.store
        .trust_project(&s.project.id)
        .await
        .expect("the test can be set up");
    if let Some(v) = verify {
        let mut settings = s.project.settings.clone();
        settings.verify = v;
        s.project = s
            .store
            .update_project_settings(&s.project.id, &settings)
            .await
            .expect("the test can be set up");
    }
    s
}

async fn task(s: &Setup, folder: &str) -> Task {
    s.store
        .create_task(&NewTask {
            project_id: s.project.id.clone(),
            title: format!("Change {folder}"),
            scope_paths: vec![format!("{folder}/**")],
            acceptance_criteria: vec!["The folder has a file".into()],
            ..Default::default()
        })
        .await
        .expect("the test can be set up")
}

async fn get(s: &Setup, t: &Task) -> Task {
    s.store
        .get_task(&t.id)
        .await
        .expect("the test can be set up")
}

async fn go(s: &Setup, sched: &Scheduler, r: &FakeRunner) {
    let tasks = TaskLoop::new(s.planner(r), Git).with_limit(LIMIT);
    sched
        .start(tasks, &s.project.id, |_| {})
        .await
        .expect("the test can be set up");
    assert!(sched.wait(&s.project.id, Duration::from_secs(40)).await);
}

fn answering(met: bool, f: impl Fn(&RunSpec) -> FakeScript + Send + Sync + 'static) -> FakeRunner {
    FakeRunner::answering(move |spec| {
        if spec.json_schema.is_some() {
            review(met, "See it.")
        } else {
            f(spec)
        }
    })
}

/// Which task's prompt this is.
fn own(spec: &RunSpec) -> &'static str {
    if spec.prompt.contains("- b/**") {
        "b"
    } else {
        "a"
    }
}

#[tokio::test]
async fn an_old_lint_failure_is_never_held_against_a_task() {
    let s = trusted(Some(VerifyCommands {
        setup: None,
        build: None,
        test: Some("true".into()),
        lint: Some("echo old complaint; exit 1".into()),
        contract: None,
    }))
    .await;
    let (a, b) = (task(&s, "a").await, task(&s, "b").await);
    let r = answering(true, |spec| {
        let n = own(spec);
        works(move |p| write(p, &format!("{n}/x.txt"), "x\n"))
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let (a, b) = (get(&s, &a).await, get(&s, &b).await);
    assert_eq!((a.status, b.status), (TaskStatus::Done, TaskStatus::Done));
}

#[tokio::test]
async fn what_passed_the_checks_is_what_is_committed() {
    // The check needs a/build/rates.txt, which the project's .gitignore hides.
    let s = trusted(Some(VerifyCommands {
        setup: None,
        build: None,
        test: Some("test ! -d a || test -e a/build/rates.txt".into()),
        lint: None,
        contract: None,
    }))
    .await;
    write(s.root(), ".gitignore", "build/\n");
    git(s.root(), &["add", "."]);
    git(s.root(), &["commit", "-qm", "ignore"]);
    let a = task(&s, "a").await;
    let r = answering(true, |_| {
        works(|p| {
            write(p, "a/x.txt", "x\n");
            write(p, "a/build/rates.txt", "1\n");
        })
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let a = get(&s, &a).await;
    let fresh = s.dir.path().join("fresh");
    git(
        s.root(),
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            fresh.to_str().unwrap(),
            BRANCH,
        ],
    );
    let ok = std::process::Command::new("sh")
        .args(["-c", "test ! -d a || test -e a/build/rates.txt"])
        .current_dir(&fresh)
        .status()
        .unwrap();
    assert!(
        a.status != TaskStatus::Done || ok.success(),
        "the task is done, but the project's own check fails on its commit"
    );
}

#[tokio::test]
async fn the_persons_stash_is_safe() {
    let s = trusted(None).await;
    write(s.root(), "invoice.txt", "MY PRECIOUS UNFINISHED WORK\n");
    git(s.root(), &["stash", "push", "-m", "mine"]);
    let before = git(s.root(), &["stash", "list"]);
    task(&s, "a").await;
    // What sessions do to see whether a test failed before: nothing changed yet, so stash saves nothing.
    let r = answering(true, |_| {
        works(|p| {
            git(p, &["stash"]);
            git(p, &["stash", "pop"]);
            git(p, &["checkout", "--", "."]);
            write(p, "a/x.txt", "x\n");
        })
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let forbidden = &r.specs()[0].disallowed_tools;
    assert!(
        forbidden.iter().any(|t| t.contains("stash"))
            || git(s.root(), &["stash", "list"]) == before,
        "the person's stash is gone"
    );
}

async fn refused(s: &Setup, sched: &Scheduler) -> Task {
    let a = task(s, "a").await;
    let r = answering(false, |_| works(|p| write(p, "a/x.txt", "good work\n")));
    go(s, sched, &r).await;
    let a = get(s, &a).await;
    assert_eq!(a.status, TaskStatus::NeedsHuman);
    a
}

#[tokio::test]
async fn mark_done_keeps_the_work_after_the_prefix_was_changed() {
    let s = trusted(None).await;
    let sched = Scheduler::new(s.store.clone());
    let a = refused(&s, &sched).await;
    s.store
        .update_project_info(&s.project.id, "billing-api", "", "PAY")
        .await
        .unwrap();
    let done = sched.accept(&Git, s.dir.path(), &a.id).await.unwrap();
    assert!(
        done.commit_sha.is_some(),
        "marked as done, and its work is not on the branch"
    );
}

#[tokio::test]
async fn mark_done_keeps_the_work_after_the_branch_was_deleted() {
    let s = trusted(None).await;
    let sched = Scheduler::new(s.store.clone());
    let a = refused(&s, &sched).await;
    git(s.root(), &["branch", "-D", BRANCH]);
    let done = sched.accept(&Git, s.dir.path(), &a.id).await;
    assert!(
        done.is_err() || done.unwrap().commit_sha.is_some(),
        "marked as done, and its work is not on a branch"
    );
}

#[tokio::test]
async fn checked_work_survives_a_look_at_the_plans_branch() {
    let s = trusted(None).await;
    git(s.root(), &["branch", BRANCH]);
    task(&s, "a").await;
    let root = s.root().to_owned();
    let r = answering(true, move |_| {
        let root = root.clone();
        works(move |p| {
            write(p, "a/x.txt", "x\n");
            // The person looks at the plan's branch while the session works.
            git(&root, &["checkout", "-q", BRANCH]);
        })
    });
    let sched = Scheduler::new(s.store.clone());
    go(&s, &sched, &r).await;
    git(s.root(), &["checkout", "-q", "main"]);
    let r2 = answering(true, |_| {
        works(|p| {
            write(p, "a/x.txt", "x\n");
        })
    });
    go(&s, &sched, &r2).await;
    let paid = r2.specs().len();
    assert_eq!(
        paid, 0,
        "work that passed every check was thrown away and paid for again"
    );
}

#[tokio::test]
async fn git_never_works_in_a_repository_around_the_data_folder() {
    let s = trusted(None).await;
    // The home folder is a repository for dotfiles; Lodestone's data folder is in it.
    let home = s.dir.path();
    git(home, &["init", "-q"]);
    git(home, &["config", "user.name", "A"]);
    git(home, &["config", "user.email", "a@acme.example"]);
    write(home, ".bashrc", "x\n");
    git(home, &["add", ".bashrc"]);
    git(home, &["commit", "-qm", "dotfiles"]);
    let before = git(home, &["status", "--porcelain", "-uno"]);
    task(&s, "a").await;
    let r = answering(true, |_| {
        works(|p| {
            write(p, "a/x.txt", "x\n");
            std::fs::remove_file(p.join(".git")).unwrap();
        })
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let after = git(home, &["status", "--porcelain", "-uno"]);
    assert_eq!(
        before, after,
        "Lodestone staged files in another repository of the person"
    );
}

#[tokio::test]
async fn a_push_from_a_session_fails_for_every_remote() {
    let s = trusted(None).await;
    git(
        s.root(),
        &["remote", "add", "one", "deploy@acme.example:billing.git"],
    );
    git(
        s.root(),
        &["remote", "add", "two", "https://acme.example/billing.git"],
    );
    git(
        s.root(),
        &[
            "remote",
            "set-url",
            "--push",
            "two",
            "https://acme.example/push.git",
        ],
    );
    task(&s, "a").await;
    let r = answering(true, |_| works(|p| write(p, "a/x.txt", "x\n")));
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let env = r.specs()[0].env.clone();
    let mut open = vec![];
    for remote in ["one", "two"] {
        let out = std::process::Command::new("git")
            .args(["remote", "get-url", "--push", remote])
            .envs(env.clone())
            .current_dir(s.root())
            .output()
            .unwrap();
        let url = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !url.starts_with("lodestone-does-not-push:") {
            open.push(url);
        }
    }
    assert!(open.is_empty(), "these can be pushed to: {open:?}");
}

#[tokio::test]
async fn a_check_cannot_put_files_into_the_checked_commit() {
    // Like a lint script that formats and stages (lint-staged).
    let s = trusted(Some(VerifyCommands {
        setup: None,
        build: None,
        test: None,
        lint: Some("if test -d a; then echo changed > invoice.txt; git add -A; fi".into()),
        contract: None,
    }))
    .await;
    task(&s, "a").await;
    let r = answering(true, |_| works(|p| write(p, "a/x.txt", "x\n")));
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let files = git(s.root(), &["diff", "--name-only", "main", BRANCH]);
    assert!(
        !files.contains("invoice.txt"),
        "a file outside the scope is in the commit"
    );
}

#[tokio::test]
async fn a_command_the_task_broke_is_its_fault() {
    let s = trusted(Some(VerifyCommands {
        setup: None,
        build: None,
        test: Some("sh a/run.sh".into()),
        lint: None,
        contract: None,
    }))
    .await;
    write(s.root(), "a/run.sh", "true\n");
    git(s.root(), &["add", "."]);
    git(s.root(), &["commit", "-qm", "run"]);
    let a = task(&s, "a").await;
    let r = answering(true, |_| works(|p| write(p, "a/run.sh", "vitets run\n")));
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let a = get(&s, &a).await;
    assert!(
        a.attempts > 1,
        "a typo of the session is taken for a missing program, and not tried again"
    );
}

#[tokio::test]
async fn the_reviewer_sees_the_change_also_with_attributes() {
    let s = trusted(None).await;
    write(s.root(), ".gitattributes", "a/** -diff\n");
    git(s.root(), &["add", "."]);
    git(s.root(), &["commit", "-qm", "attr"]);
    task(&s, "a").await;
    let r = answering(true, |_| {
        works(|p| write(p, "a/x.sql", "DROP TABLE invoices;\n"))
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let prompt = r.specs()[1].prompt.clone();
    assert!(prompt.contains("DROP TABLE"));
}

#[tokio::test]
async fn a_crash_while_marking_done_loses_no_commit() {
    let s = trusted(None).await;
    let sched = Scheduler::new(s.store.clone());
    let a = refused(&s, &sched).await;
    // Killed after the commit reached the branch and before the database knew.
    let tree = s
        .dir
        .path()
        .join("worktrees")
        .join(&s.project.id)
        .join(&a.id);
    git(&tree, &["add", "-A"]);
    git(&tree, &["commit", "-qm", "[lodestone] accepted"]);
    let c = git(&tree, &["rev-parse", "HEAD"]);
    git(
        s.root(),
        &["update-ref", &format!("refs/heads/{BRANCH}"), &c],
    );
    lodestone_orchestrator::recover::recover(&s.store, &Git, s.dir.path())
        .await
        .unwrap();
    let done = sched.accept(&Git, s.dir.path(), &a.id).await.unwrap();
    assert_eq!(done.commit_sha.as_deref(), Some(c.as_str()));
}

#[tokio::test]
async fn a_repository_without_commit_in_the_folder_is_refused_and_does_not_block_for_ever() {
    let s = trusted(None).await;
    let a = task(&s, "a").await;
    let sched = Scheduler::new(s.store.clone());
    let r = answering(true, |_| {
        works(|p| {
            write(p, "a/x.txt", "x\n");
            write(p, "a/fixture/kept.txt", "k\n");
            git(&p.join("a/fixture"), &["init", "-q"]);
        })
    });
    go(&s, &sched, &r).await;
    let refused = get(&s, &a).await;
    assert_eq!(refused.status, TaskStatus::NeedsHuman);
    assert!(r.specs()[1]
        .prompt
        .contains("a/fixture is a git repository of its own"));
    sched.retry(&a.id, "").await.unwrap();
    let good = answering(true, |_| works(|p| write(p, "a/x.txt", "x\n")));
    go(&s, &sched, &good).await;
    assert_eq!(get(&s, &a).await.status, TaskStatus::Done);
    let left = git(
        s.root(),
        &["for-each-ref", "--format=%(refname)", "refs/lodestone/left"],
    );
    assert_eq!(
        git(s.root(), &["show", &format!("{left}:a/fixture/kept.txt")]),
        "k"
    );
}

#[tokio::test]
async fn a_python_project_is_checked_with_its_changed_code() {
    let s = trusted(None).await;
    let root = s.root().display().to_string();
    // The person's environment ends with their own folder, as after `pip install -e .`.
    let line = format!(
        "PYTHONPATH=\"$PYTHONPATH:{root}/src\" python3 -c 'import rates; assert rates.RATE == 1'"
    );
    let mut settings = s.project.settings.clone();
    settings.verify = VerifyCommands {
        test: Some(line),
        ..Default::default()
    };
    s.store
        .update_project_settings(&s.project.id, &settings)
        .await
        .unwrap();
    write(
        s.root(),
        "pyproject.toml",
        "[project]\nname='rates'\nversion='1'\n",
    );
    write(s.root(), "src/rates/__init__.py", "RATE = 1\n");
    git(s.root(), &["add", "."]);
    git(s.root(), &["commit", "-qm", "py"]);
    let a = task(&s, "src").await;
    let r = answering(true, |_| {
        works(|p| write(p, "src/rates/__init__.py", "RATE = 'broken'\n"))
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    assert_eq!(get(&s, &a).await.status, TaskStatus::NeedsHuman);
}

#[tokio::test]
async fn a_project_whose_submodules_are_needed_is_refused_before_tokens_are_spent() {
    let build = VerifyCommands {
        build: Some("test -e vendor/lib.txt".into()),
        ..Default::default()
    };
    let s = trusted(Some(build)).await;
    let lib = s.dir.path().join("lib");
    write(&lib, "lib.txt", "x\n");
    git(&lib, &["init", "-q"]);
    git(&lib, &["add", "."]);
    let own = [
        "-c",
        "user.name=A",
        "-c",
        "user.email=a@acme.example",
        "commit",
        "--allow-empty",
        "-qm",
        "lib",
    ];
    git(&lib, &own);
    let from = lib.display().to_string();
    git(
        s.root(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &from,
            "vendor",
        ],
    );
    git(s.root(), &["commit", "-qm", "sub"]);
    let a = task(&s, "a").await;
    let r = answering(true, |_| works(|p| write(p, "a/x.txt", "x\n")));
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    let a = get(&s, &a).await;
    assert!(r.specs().is_empty());
    assert_eq!(a.status, TaskStatus::Ready);
    assert!(a.status_reason.unwrap().contains("submodules"));
}

#[tokio::test]
async fn the_persons_diff_settings_change_nothing() {
    let s = trusted(None).await;
    git(s.root(), &["config", "diff.mnemonicPrefix", "true"]);
    git(s.root(), &["config", "diff.ignoreSubmodules", "all"]);
    let a = task(&s, "a").await;
    let r = answering(true, |_| works(|p| write(p, "a/x.txt", "x\n")));
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    assert!(r.specs()[1]
        .prompt
        .contains("diff --git a/a/x.txt b/a/x.txt"));
    assert_eq!(get(&s, &a).await.status, TaskStatus::Done);

    let b = task(&s, "b").await;
    let r = answering(true, |_| {
        works(|p| {
            write(p, "b/inner/lost.txt", "lost\n");
            let inner = p.join("b/inner");
            git(&inner, &["init", "-q"]);
            git(&inner, &["add", "."]);
            git(
                &inner,
                &[
                    "-c",
                    "user.name=A",
                    "-c",
                    "user.email=a@acme.example",
                    "commit",
                    "--allow-empty",
                    "-qm",
                    "i",
                ],
            );
            git(p, &["add", "b"]);
        })
    });
    go(&s, &Scheduler::new(s.store.clone()), &r).await;
    assert_eq!(get(&s, &b).await.status, TaskStatus::NeedsHuman);
}
