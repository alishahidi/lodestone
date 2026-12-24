//! What Lodestone finds, and puts right, after it was killed or closed in the middle of its work.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{git, review, works, write, Setup, LIMIT};
use lodestone_domain::{ProjectStatus, RunExitStatus, RunKind, Task, TaskStatus};
use lodestone_git::{
    Change, CommittedFile, Git, GitError, Merged, PlanBranch, PushAddress, Snapshot, Vcs, Worktree,
};
use lodestone_orchestrator::recover::{recover, remove_worktrees};
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_orchestrator::stop::Stop;
use lodestone_planner::run::Planner;
use lodestone_runner::fake::FakeRunner;
use lodestone_runner::ClaudeRunner;
use lodestone_store::{NewRun, NewTask, Store, DB_FILE_NAME};

const BRANCH: &str = "lodestone/tasks";

#[tokio::test]
async fn what_a_session_was_watched_with_goes_and_its_log_stays() {
    let setup = Setup::new().await;
    for file in ["a.jsonl", "a.rules.json", "a.mcp.json", "a.advice.txt"] {
        write(&setup.dir.path().join("runs"), file, "x");
    }
    write(
        &setup.dir.path().join("runs"),
        "t.library/skills/a/SKILL.md",
        "x",
    );
    let done = recover(&setup.store, &Git, setup.dir.path()).await;
    done.unwrap();
    let left = std::fs::read_dir(setup.dir.path().join("runs")).unwrap();
    let left: Vec<_> = left.map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, ["a.jsonl"]);
}

fn folder(setup: &Setup, task: &Task) -> std::path::PathBuf {
    let all = setup.dir.path().join("worktrees");
    all.join(&setup.project.id).join(&task.id)
}

/// A task as it is in the middle of its work: active, with a run and a folder with changes.
async fn in_the_middle(setup: &Setup) -> (Task, Worktree) {
    let task = setup.task().await;
    let store = &setup.store;
    for to in [TaskStatus::Ready, TaskStatus::InProgress] {
        store
            .set_task_status(&task.id, to, None)
            .await
            .expect("the test can be set up");
    }
    let run = NewRun {
        project_id: setup.project.id.clone(),
        task_id: Some(task.id.clone()),
        kind: RunKind::Execute,
        model: String::new(),
        log_path: None,
        packet: None,
    };
    store
        .create_run(&run)
        .await
        .expect("the test can be set up");
    let running = ProjectStatus::Running;
    let set = store.set_project_status(&setup.project.id, running, None);
    set.await.expect("the test can be set up");
    let branch = PlanBranch::new(BRANCH).expect("the test can be set up");
    let tip = Git
        .open_branch(setup.root(), &branch)
        .await
        .expect("the test can be set up");
    let path = folder(setup, &task);
    let tree = Git
        .add_worktree(setup.root(), &path, &tip)
        .await
        .expect("the test can be set up");
    write(&tree.path, "invoice.txt", "total\nrate\n");
    (task, tree)
}

/// Its work is committed, and the commit is noted.
async fn committed(setup: &Setup, task: &Task, tree: &Worktree) -> String {
    let store = &setup.store;
    let verifying = store.set_task_status(&task.id, TaskStatus::Verifying, None);
    verifying.await.expect("the test can be set up");
    Git.collect(tree).await.expect("the test can be set up");
    let commit = Git
        .commit(tree, "Add a rate")
        .await
        .expect("the test can be set up");
    let result = store.set_task_result(&task.id, Some("Added."), Some(&commit));
    result.await.expect("the test can be set up");
    commit
}

async fn recovered(setup: &Setup) {
    recover(&setup.store, &Git, setup.dir.path())
        .await
        .expect("the test can be set up");
}

#[tokio::test]
async fn an_interrupted_task_is_ready_again_and_its_work_is_kept() {
    let setup = Setup::new().await;
    let (task, tree) = in_the_middle(&setup).await;
    recovered(&setup).await;

    let task = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    assert_eq!(runs[0].exit_status, RunExitStatus::Interrupted);
    let project = setup.store.get_project(&setup.project.id).await.unwrap();
    assert_eq!(project.status, ProjectStatus::Paused, "it waits for a yes");
    let reason = project.status_reason.unwrap();
    assert!(reason.contains("closed while"), "{reason}");
    assert!(!tree.path.exists());
    let args = ["for-each-ref", "--format=%(refname)", "refs/lodestone/left"];
    let left = git(setup.root(), &args);
    let text = git(setup.root(), &["show", &format!("{left}:invoice.txt")]);
    assert_eq!(text, "total\nrate");

    // A second time there is nothing to do.
    recovered(&setup).await;
    let again = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!(again.updated_at, task.updated_at);
}

#[tokio::test]
async fn a_task_whose_commit_is_on_the_branch_is_done() {
    let setup = Setup::new().await;
    let (task, tree) = in_the_middle(&setup).await;
    let commit = committed(&setup, &task, &tree).await;
    let branch = PlanBranch::new(BRANCH).unwrap();
    Git.merge(setup.root(), &tree, &branch).await.unwrap();
    recovered(&setup).await;
    let task = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!((task.status, task.attempts), (TaskStatus::Done, 1));
    assert_eq!(task.commit_sha, Some(commit));
    assert!(!tree.path.exists());
    let project = setup.store.get_project(&setup.project.id).await.unwrap();
    assert_eq!(project.status, ProjectStatus::Completed, "it was the last");
}

#[tokio::test]
async fn a_commit_that_did_not_reach_the_branch_does_not_count() {
    let setup = Setup::new().await;
    let (task, tree) = in_the_middle(&setup).await;
    let commit = committed(&setup, &task, &tree).await;
    recovered(&setup).await;
    let task = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!(task.status, TaskStatus::Ready);
    assert_eq!((task.commit_sha, task.summary), (None, None));
    // The work itself is still there for a person who looks for it.
    let holders = ["for-each-ref", "--contains", &commit];
    assert!(git(setup.root(), &holders).contains("refs/lodestone/left/"));
}

#[tokio::test]
async fn when_git_cannot_tell_a_person_decides() {
    let setup = Setup::new().await;
    let (task, tree) = in_the_middle(&setup).await;
    committed(&setup, &task, &tree).await;
    let away = setup.dir.path().join("moved");
    std::fs::rename(setup.root(), &away).unwrap();
    recovered(&setup).await;
    let task = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    assert!(task.status_reason.unwrap().contains("could not look"));
    assert!(tree.path.exists(), "nothing is thrown away");
}

#[tokio::test]
async fn the_folder_of_a_task_that_needs_a_person_stays() {
    let setup = Setup::new().await;
    let (task, tree) = in_the_middle(&setup).await;
    let human = TaskStatus::NeedsHuman;
    let set = setup.store.set_task_status(&task.id, human, Some("No."));
    set.await.unwrap();
    recovered(&setup).await;
    assert!(tree.path.exists());
    let kept = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!(kept.status_reason.as_deref(), Some("No."));

    // Until its project is deleted.
    let project = &setup.project;
    remove_worktrees(&Git, setup.dir.path(), project, &[]).await;
    assert!(!tree.path.exists());
}

#[tokio::test]
async fn the_commit_is_noted_before_it_reaches_the_branch() {
    let setup = Setup::new().await;
    setup.store.trust_project(&setup.project.id).await.unwrap();
    let task = setup.task().await;
    let runner = FakeRunner::new([
        works(|p| write(p, "invoice.txt", "total\nrate\n")),
        review(true, "Yes."),
    ]);
    let tasks = TaskLoop::new(
        setup.planner(&runner),
        NoMerge(setup.store.clone(), task.id.clone()),
    );
    let stop = Stop::default();
    let id = task.id;
    let error = tasks.with_limit(LIMIT).run(&id, &stop, |_| {}).await;
    assert!(error.unwrap_err().to_string().contains("noted"));
    // It did not get there, so it is not kept either.
    let task = setup.store.get_task(&id).await.unwrap();
    assert_eq!((task.status, task.commit_sha), (TaskStatus::Ready, None));
}

/// Git, but when it should merge it says whether the commit was noted.
struct NoMerge(Store, String);

impl Vcs for NoMerge {
    async fn open_branch(&self, root: &Path, branch: &PlanBranch) -> Result<String, GitError> {
        Git.open_branch(root, branch).await
    }
    async fn catch_up(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: Option<&PlanBranch>,
    ) -> Result<String, GitError> {
        Git.catch_up(root, branch, base).await
    }
    async fn add_worktree(
        &self,
        root: &Path,
        path: &Path,
        commit: &str,
    ) -> Result<Worktree, GitError> {
        Git.add_worktree(root, path, commit).await
    }
    async fn collect(&self, tree: &Worktree) -> Result<Vec<Change>, GitError> {
        Git.collect(tree).await
    }
    async fn restore(&self, tree: &Worktree) -> Result<(), GitError> {
        Git.restore(tree).await
    }
    async fn diff(&self, tree: &Worktree) -> Result<String, GitError> {
        Git.diff(tree).await
    }
    async fn commit(&self, tree: &Worktree, message: &str) -> Result<String, GitError> {
        Git.commit(tree, message).await
    }
    async fn merge(&self, _: &Path, tree: &Worktree, _: &PlanBranch) -> Result<Merged, GitError> {
        let noted = self
            .0
            .get_task(&self.1)
            .await
            .expect("the task is there")
            .commit_sha;
        let head = git(&tree.path, &["rev-parse", "HEAD"]);
        let said = if noted == Some(head) { "noted" } else { "lost" };
        Err(GitError::TimedOut {
            command: said.into(),
            minutes: 10,
        })
    }
    async fn forget_below(&self, root: &Path, folder: &Path) -> Result<(), GitError> {
        Git.forget_below(root, folder).await
    }
    async fn head(&self, root: &Path) -> Result<String, GitError> {
        Git.head(root).await
    }
    async fn begin_in_folder(&self, root: &Path, branch: &str) -> Result<String, GitError> {
        Git.begin_in_folder(root, branch).await
    }
    async fn land(
        &self,
        root: &Path,
        tree: &Worktree,
        branch: &str,
        task: &str,
    ) -> Result<Merged, GitError> {
        Git.land(root, tree, branch, task).await
    }
    async fn has_landed(&self, root: &Path, task: &str, commit: &str) -> Result<bool, GitError> {
        Git.has_landed(root, task, commit).await
    }
    async fn take_out_of_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        Git.take_out_of_folder(root, branch, task, commit).await
    }
    async fn put_back_in_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        Git.put_back_in_folder(root, branch, task, commit).await
    }
    async fn remove_worktree(&self, root: &Path, path: &Path) -> Result<(), GitError> {
        Git.remove_worktree(root, path).await
    }
    async fn open_worktree(&self, root: &Path, path: &Path) -> Result<Option<Worktree>, GitError> {
        Git.open_worktree(root, path).await
    }
    async fn peek(&self, tree: &Worktree) -> Result<String, GitError> {
        Git.peek(tree).await
    }
    async fn snapshot(&self, tree: &Worktree, before: Option<&str>) -> Result<Snapshot, GitError> {
        Git.snapshot(tree, before).await
    }
    async fn go_to(
        &self,
        tree: &Worktree,
        from: &str,
        snapshot: &str,
    ) -> Result<Worktree, GitError> {
        Git.go_to(tree, from, snapshot).await
    }
    async fn compare(
        &self,
        tree: &Worktree,
        from: &str,
        to: &str,
    ) -> Result<Vec<Change>, GitError> {
        Git.compare(tree, from, to).await
    }
    async fn show(&self, root: &Path, commit: &str) -> Result<String, GitError> {
        Git.show(root, commit).await
    }
    async fn ignored(&self, tree: &Worktree) -> Result<Vec<String>, GitError> {
        Git.ignored(tree).await
    }
    async fn remove_ignored(&self, tree: &Worktree, paths: &[String]) -> Result<(), GitError> {
        Git.remove_ignored(tree, paths).await
    }
    async fn push_addresses(&self, root: &Path) -> Result<Vec<PushAddress>, GitError> {
        Git.push_addresses(root).await
    }
    async fn files(&self, root: &Path, commit: &str) -> Result<Vec<CommittedFile>, GitError> {
        Git.files(root, commit).await
    }
    async fn texts(
        &self,
        root: &Path,
        ids: &[String],
        most: u64,
    ) -> Result<Vec<Option<String>>, GitError> {
        Git.texts(root, ids, most).await
    }
    async fn take_back(
        &self,
        root: &Path,
        branch: &PlanBranch,
        commit: &str,
        keep: &str,
    ) -> Result<(), GitError> {
        Git.take_back(root, branch, commit, keep).await
    }
    async fn bring_back(
        &self,
        root: &Path,
        branch: &PlanBranch,
        commit: &str,
    ) -> Result<(), GitError> {
        Git.bring_back(root, branch, commit).await
    }
    async fn is_on_a_branch(&self, root: &Path, commit: &str) -> Result<bool, GitError> {
        Git.is_on_a_branch(root, commit).await
    }
}

/// The data folder and the project, when this program was started by the test below.
const WORK: &str = "LODESTONE_TEST_WORK";

fn real(dir: &Path, store: &Store) -> TaskLoop<ClaudeRunner, Git> {
    let runner = ClaudeRunner::new(dir.join("claude"));
    TaskLoop::new(Planner::new(runner, store.clone(), dir), Git).with_limit(LIMIT)
}

/// Plays Lodestone: works on a project until it is killed. Alone it is no test.
#[tokio::test]
async fn a_lodestone_to_kill() {
    let Ok(work) = std::env::var(WORK) else {
        return;
    };
    let (dir, project) = work.split_once('|').unwrap();
    let dir = Path::new(dir);
    let store = Store::open(&dir.join(DB_FILE_NAME)).await.unwrap();
    let scheduler = Scheduler::new(store.clone());
    let started = scheduler.start(real(dir, &store), project, |_| {}).await;
    started.unwrap();
    scheduler.wait(project, Duration::from_secs(60)).await;
}

/// Changes the file of its task. The second task takes for ever while `slow` exists.
const CLAUDE: &str = r##"#!/bin/bash
here=$(dirname "$0")
case "$*" in *--input-format*) read -r prompt ;; *) prompt=$(cat) ;; esac
end='"type":"result","subtype":"success","is_error":false,"session_id":"s","total_cost_usd":0.01,"usage":{"input_tokens":10,"output_tokens":5}'
case "$*" in *json-schema*)
  echo "{$end,\"structured_output\":{\"criteria\":[{\"number\":1,\"met\":true,\"reason\":\"Yes.\"}]}}"; exit ;;
esac
file=one
case "$prompt" in *"Change two"*) file=two ;; esac
mkdir -p $file; echo half > $file/a.txt
if [ $file = two ] && [ -e "$here/slow" ]; then echo $$ > "$here/claude.pid"; sleep 63; fi
echo whole > $file/a.txt
echo "{$end,\"result\":\"Changed $file.\"}"
"##;

#[tokio::test]
async fn a_killed_lodestone_goes_on_where_it_was() {
    let setup = Setup::new().await;
    let (dir, id) = (setup.dir.path(), &setup.project.id);
    setup.store.trust_project(id).await.unwrap();
    for name in ["one", "two"] {
        let new = NewTask {
            project_id: id.clone(),
            title: format!("Change {name}"),
            scope_paths: vec![format!("{name}/**")],
            acceptance_criteria: vec!["It is there".into()],
            ..Default::default()
        };
        setup.store.create_task(&new).await.unwrap();
    }
    write(dir, "claude.draft", CLAUDE);
    // Copied by another program: a file that is open for writing here cannot be run.
    let copied = Command::new("cp")
        .args(["claude.draft", "claude"])
        .current_dir(dir)
        .status();
    assert!(copied.unwrap().success());
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(dir.join("claude"), mode).unwrap();
    write(dir, "slow", "");

    let mut lodestone = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_lodestone_to_kill"])
        .env(WORK, format!("{}|{id}", dir.display()))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = dir.join("claude.pid");
    for _ in 0..1000 {
        if pid.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(pid.exists(), "the second task began");
    lodestone.kill().unwrap();
    lodestone.wait().unwrap();

    let statuses = || async {
        let tasks = setup.store.list_tasks(id).await.unwrap();
        tasks.iter().map(|t| t.status).collect::<Vec<_>>()
    };
    use TaskStatus::*;
    assert_eq!(statuses().await, [Done, InProgress]);
    recovered(&setup).await;
    assert_eq!(statuses().await, [Done, Ready]);

    std::fs::remove_file(dir.join("slow")).unwrap();
    let scheduler = Scheduler::new(setup.store.clone());
    let tasks = real(dir, &setup.store);
    scheduler.start(tasks, id, |_| {}).await.unwrap();
    assert!(scheduler.wait(id, Duration::from_secs(30)).await);
    assert_eq!(statuses().await, [Done, Done]);
    let log = git(setup.root(), &["log", "--format=%s", BRANCH, "^main"]);
    assert_eq!(log, "[lodestone] Change two\n[lodestone] Change one");
    let text = git(setup.root(), &["show", &format!("{BRANCH}:two/a.txt")]);
    assert_eq!(text, "whole");
}

#[tokio::test]
async fn a_task_between_two_attempts_is_ready_again() {
    let setup = Setup::new().await;
    let (task, _) = in_the_middle(&setup).await;
    let failed = setup
        .store
        .set_task_status(&task.id, TaskStatus::Failed, Some("Tests"));
    failed.await.unwrap();
    recovered(&setup).await;
    let task = setup.store.get_task(&task.id).await.unwrap();
    assert_eq!(task.status, TaskStatus::Ready);
}
