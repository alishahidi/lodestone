//! What the folder of a task gets before a session starts: the setup command, copies of the user's files, variables.
#![cfg(unix)]

mod common;

use std::sync::{Arc, Mutex};

use common::{ends_with, git, review, works, write, Setup};
use lodestone_domain::{ProjectSettings, TaskStatus};
use lodestone_git::{copied, put_copies, values_in_files, values_of_copies, Git, Vcs};
use lodestone_orchestrator::look::LookFix;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::fake::FakeRunner;
use serde_json::json;

#[allow(clippy::unwrap_used)]
async fn with(settings: ProjectSettings) -> Setup {
    let s = Setup::new().await;
    write(s.root(), ".gitignore", ".env\n");
    git(s.root(), &["add", "."]);
    git(s.root(), &["commit", "-qm", "Ignore"]);
    write(s.root(), ".env", "API_TOKEN=acme-4711-secret\n");
    s.store.trust_project(&s.project.id).await.unwrap();
    s.store
        .update_project_settings(&s.project.id, &settings)
        .await
        .unwrap();
    s
}

#[tokio::test]
async fn a_folder_is_set_up_and_its_copies_reach_no_commit_and_no_log() {
    let mut settings = ProjectSettings {
        copied_files: vec![".env".into()],
        ..ProjectSettings::default()
    };
    settings
        .variables
        .insert("PORT".into(), "$LODESTONE_PORT".into());
    settings.verify.setup = Some("echo ready > /dev/null && test -e .env".into());
    // It fails once the task is done, and prints what is in the copy.
    settings.verify.test = Some("test ! -e src/new.txt || { cat .env; exit 1; }".into());
    settings.max_attempts = 1;
    let s = with(settings).await;
    let task = s.task().await;
    let env = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&env);
    let runner = FakeRunner::answering(move |spec| {
        if spec.json_schema.is_some() {
            return review(true, "yes");
        }
        seen.lock().unwrap().clone_from(&spec.env);
        // The session also makes git see the copy.
        works(|folder| {
            assert!(folder.join(".env").is_file());
            write(folder, "src/new.txt", "rate\n");
            write(folder, ".gitignore", "\n");
        })
    });
    let work = TaskLoop::new(s.planner(&runner), Git);
    let done = work.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::NeedsHuman);
    let env = env.lock().unwrap().clone();
    let value = |name: &str| env.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    assert!(value("PORT").is_some_and(|p| p.parse::<u16>().is_ok()));
    assert_eq!(value("PORT"), value("LODESTONE_PORT"));
    let runs = s.store.list_task_runs(&task.id).await.unwrap();
    let kept = serde_json::to_string(&runs).unwrap();
    assert!(kept.contains("[hidden]"), "{kept}");
    assert!(!kept.contains("acme-4711"), "{kept}");
    // No commit, no checkpoint and nothing that git keeps has it.
    let all = git(s.root(), &["cat-file", "--batch-all-objects", "--batch"]);
    assert!(!all.contains("acme-4711"));
}

#[tokio::test]
async fn a_setup_that_fails_and_a_file_that_could_be_committed_start_no_session() {
    for (command, file, why) in [
        ("echo no database; exit 3", ".env", "no database"),
        ("true", "invoice.txt", "git does not ignore it"),
        ("true", ".env.local", "is not in your folder"),
    ] {
        let mut settings = ProjectSettings::default();
        settings.verify.setup = Some(command.into());
        settings.copied_files = vec![file.into()];
        let s = with(settings).await;
        write(s.root(), ".gitignore", ".env*\n");
        git(s.root(), &["commit", "-qam", "Ignore more"]);
        let task = s.task().await;
        let runner = FakeRunner::answering(|_| panic!("a session started"));
        let work = TaskLoop::new(s.planner(&runner), Git);
        let ended = work.run(&task.id, &Stop::default(), |_| {}).await;
        let Err(e @ TaskError::Checks(_)) = ended else {
            panic!("{ended:?}");
        };
        assert!(e.to_string().contains(why), "{e}");
    }
}

#[tokio::test]
async fn a_look_at_a_project_says_what_a_task_would_miss_and_leaves_nothing() {
    let mut settings = ProjectSettings::default();
    settings.verify.test = Some("test -e .env || { echo no key; exit 1; }".into());
    let s = with(settings.clone()).await;
    let sched = Scheduler::new(s.store.clone());
    let limit = std::time::Duration::from_secs(30);
    let look = || sched.look_at(&Git, s.dir.path(), &s.project.id, limit);
    let found = look().await.unwrap();
    let [failed, file] = &found.findings[..] else {
        panic!("{found:?}");
    };
    assert!(failed.stops && failed.output.as_deref() == Some("no key"));
    let fix = LookFix::CopyFile {
        file: ".env".into(),
    };
    assert_eq!(file.fix, fix);
    settings.copied_files = vec![".env".into()];
    s.store
        .update_project_settings(&s.project.id, &settings)
        .await
        .unwrap();
    assert_eq!(look().await.unwrap().findings, []);
    let kept = sched.last_look(&s.project.id).await.unwrap();
    assert!(kept.is_some_and(|k| k.checks.len() == 1));
    assert_eq!(git(s.root(), &["worktree", "list"]).lines().count(), 1);
    assert_eq!(git(s.root(), &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn a_new_try_can_go_on_with_the_work_of_the_last_one() {
    let mut settings = ProjectSettings::default();
    settings.verify.test =
        Some("test ! -e src/a.txt || test -e src/b.txt || { echo b is missing; exit 1; }".into());
    settings.max_attempts = 1;
    let s = with(settings).await;
    let task = s.task().await;
    let prompts = Arc::new(Mutex::new(Vec::new()));
    let told = Arc::clone(&prompts);
    let runner = FakeRunner::answering(move |spec| {
        if spec.json_schema.is_some() {
            return review(true, "yes");
        }
        told.lock().unwrap().push(spec.prompt.clone());
        works(|folder| {
            let next = if folder.join("src/a.txt").exists() {
                "src/b.txt"
            } else {
                "src/a.txt"
            };
            write(folder, next, "rate\n");
        })
    });
    let work = TaskLoop::new(s.planner(&runner), Git);
    let first = work.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(first.status, TaskStatus::NeedsHuman);
    let sched = Scheduler::new(s.store.clone());
    let again = sched.retry_with_work(&Git, s.dir.path(), &task.id, "Mind the cents.");
    assert_eq!(again.await.unwrap().status, TaskStatus::Ready);
    let done = work.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done, "{done:?}");
    let prompts = prompts.lock().unwrap();
    assert!(prompts[1].contains("b is missing") && prompts[1].contains("Mind the cents."));
    let files = git(
        s.root(),
        &["ls-tree", "-r", "--name-only", &done.commit_sha.unwrap()],
    );
    assert!(files.contains("src/a.txt") && files.contains("src/b.txt"));
}

fn copying() -> ProjectSettings {
    ProjectSettings {
        copied_files: vec![".env".into()],
        ..ProjectSettings::default()
    }
}

#[tokio::test]
async fn a_task_with_an_ignored_copy_ends_done_and_its_reviewer_cannot_read_it() {
    let s = with(copying()).await;
    let task = s.task().await;
    let runner = FakeRunner::answering(move |spec| {
        if spec.json_schema.is_none() {
            return works(|folder| write(folder, "src/new.txt", "rate\n"));
        }
        let closed = |rule: &str| spec.disallowed_tools.iter().any(|t| t == rule);
        assert!(closed("Read(**/.env)"), "{:?}", spec.disallowed_tools);
        assert_eq!(spec.hidden.0, ["acme-4711-secret"]);
        review(true, "yes")
    });
    let work = TaskLoop::new(s.planner(&runner), Git);
    let done = work.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done, "{done:?}");
    let all = git(s.root(), &["cat-file", "--batch-all-objects", "--batch"]);
    assert!(!all.contains("acme-4711"));
}

#[tokio::test]
async fn kept_work_is_still_there_when_the_new_session_breaks_off_or_lodestone_closes() {
    let mut settings = ProjectSettings::default();
    settings.verify.test =
        Some("test ! -e src/a.txt || test -e src/b.txt || { echo b is missing; exit 1; }".into());
    settings.max_attempts = 1;
    let s = with(settings).await;
    let task = s.task().await;
    let count = Arc::new(Mutex::new(0));
    let runner = FakeRunner::answering(move |spec| {
        if spec.json_schema.is_some() {
            return review(true, "yes");
        }
        let mut count = count.lock().unwrap();
        *count += 1;
        assert_eq!(spec.cwd.join("src/a.txt").exists(), *count > 1);
        match *count {
            1 => works(|folder| write(folder, "src/a.txt", "rate\n")),
            2 => {
                let mut broken = ends_with(
                    json!({"subtype": "error_during_execution", "is_error": true, "result": "API Error: Connection error."}),
                );
                let step = json!({"type": "assistant", "message": {"id": "m", "role": "assistant", "content": [
                    {"type": "tool_use", "id": "t", "name": "Read", "input": {"file_path": "x"}}]}});
                broken.lines.insert(0, step.to_string());
                broken
            }
            _ => works(|folder| write(folder, "src/b.txt", "rate\n")),
        }
    });
    let work = TaskLoop::new(s.planner(&runner), Git);
    work.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    let sched = Scheduler::new(s.store.clone());
    let again = sched.retry_with_work(&Git, s.dir.path(), &task.id, "");
    again.await.unwrap();
    let broken = work.run(&task.id, &Stop::default(), |_| {}).await;
    assert!(broken.is_err(), "{broken:?}");
    // As if Lodestone was closed in the middle of the next one.
    let active = TaskStatus::InProgress;
    s.store
        .set_task_status(&task.id, active, None)
        .await
        .unwrap();
    lodestone_orchestrator::recover::recover(&s.store, &Git, s.dir.path())
        .await
        .unwrap();
    let done = work.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done, "{done:?}");
    assert!(!s.store.is_to_go_on(&task.id).await.unwrap());
}

#[tokio::test]
async fn a_copy_that_was_changed_stays_and_is_never_forgotten() {
    let s = with(ProjectSettings::default()).await;
    let head = git(s.root(), &["rev-parse", "HEAD"]);
    let place = s.dir.path().join("wt");
    let tree = Git
        .add_worktree(s.root(), &place, head.trim())
        .await
        .unwrap();
    let files = [".env".to_owned()];
    let put = |files: &[String]| {
        let files = files.to_vec();
        let (root, folder) = (s.root().to_owned(), tree.path.clone());
        async move { put_copies(&root, &folder, &files).await.unwrap() }
    };
    let now = || std::fs::read_to_string(tree.path.join(".env")).unwrap_or_default();
    put(&files).await;
    write(s.root(), ".env", "API_TOKEN=acme-4712-secret\n");
    put(&files).await;
    assert!(
        now().contains("4712"),
        "a copy that nobody changed is made anew"
    );
    write(&tree.path, ".env", "API_TOKEN=my-test-database\n");
    put(&files).await;
    assert!(now().contains("my-test-database"));
    // Taken out of the settings, it is still known, and no commit has it.
    put(&[]).await;
    assert_eq!(copied(&tree.path), files);
    assert_eq!(values_of_copies(&tree.path), ["my-test-database"]);
    write(&tree.path, ".gitignore", "\n");
    let changes = Git.collect(&tree).await.unwrap();
    assert!(changes.iter().all(|c| c.path != ".env"), "{changes:?}");
}

#[tokio::test]
async fn values_are_found_in_every_usual_form() {
    let dir = tempfile::tempdir().unwrap();
    let text = "//registry.npmjs.org/:_authToken=acme-npm-4711\nA_KEY=\"acme-one-4711\" # live\nYWNtZS1iYXJlLTQ3MTE=\n\
                PIN=482913\nurl=postgres://u:acme-pw@db/x\n// a comment: nothing-to-hide-1\n";
    write(dir.path(), "secrets", text);
    let values = values_in_files(dir.path(), &["secrets".to_owned()]);
    for value in [
        "acme-npm-4711",
        "acme-one-4711",
        "YWNtZS1iYXJlLTQ3MTE=",
        "482913",
        "acme-pw",
    ] {
        assert!(values.iter().any(|v| v == value), "{value}: {values:?}");
    }
    assert!(!values.iter().any(|v| v.contains("nothing")), "{values:?}");
}
