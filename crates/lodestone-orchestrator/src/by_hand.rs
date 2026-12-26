//! Work that the user does by hand in the folder of a task, with the same session and the same guard, and how it comes
//! back to Lodestone.
//!
//! The user's terminal is a process of its own. What keeps two from writing in one folder is the database: a task is
//! given to one holder at a time, in one write.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_domain::{
    CheckpointKind, Run, RunKind, SessionHolder, Task, TaskStatus, ToolSession,
};
use lodestone_git::{take_copies, Vcs, Worktree};
use lodestone_planner::run::{numbered, task_text};
use lodestone_runner::ClaudeRunner;
use lodestone_store::{
    now_ms, NewCheckpoint, NewSession, Store, StoreError, TaskResume, BY_HAND as BY_HAND_MODEL,
};

use crate::commands::{copy_files, environment};
use crate::decide::open_folder;
use crate::goback::{already_begun, last_session};
use crate::guard::{Programs, Watched};
use crate::run::{branch_of, given_to, work_spec, worktree_of, TaskError, NOT_REVIEWED};
use crate::schedule::Scheduler;
use crate::steer::RESUMED;

/// The name of the tool whose sessions these are.
pub(crate) const CLAUDE_CODE: &str = "claude_code";

/// The folder in the data folder with what sessions of the user are watched with. Not beside the logs: Lodestone clears
/// up there when it starts, and these sessions outlive it.
const FOLDER: &str = "by-hand";

/// What a task without a summary of its own is told to have.
const BY_HAND: &str = "The user worked on this by hand.";

fn refuse<T>(why: impl Into<String>) -> Result<T, TaskError> {
    Err(TaskError::NotReady(why.into()))
}

fn lock_of(data_dir: &Path, task_id: &str) -> PathBuf {
    data_dir.join(FOLDER).join(format!("{task_id}.lock"))
}

/// Locks the task for one terminal. `None` when another one has it.
pub(crate) fn lock(data_dir: &Path, task_id: &str) -> Result<Option<File>, TaskError> {
    let path = lock_of(data_dir, task_id);
    let broken = |e: std::io::Error| TaskError::NotReady(format!("{}: {e}", path.display()));
    std::fs::create_dir_all(data_dir.join(FOLDER)).map_err(broken)?;
    let file = File::create(&path).map_err(broken)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        // Without a lock nobody can say that the folder is free.
        Err(TryLockError::Error(e)) => Err(broken(e)),
    }
}

/// The lock of [`hold`]. A program that starts at the same time has a copy of the file until it runs, and the lock would
/// live as long as the copy. So it is given back and not only closed.
pub(crate) struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        if let Err(e) = self.0.unlock() {
            tracing::warn!("The lock of a task was not given back: {e}");
        }
    }
}

/// Locks a task for a moment, so that no terminal opens it while its folder changes. The status of the task has to be
/// read again after this.
pub(crate) fn hold(data_dir: &Path, task: &Task) -> Result<Held, TaskError> {
    lock(data_dir, &task.id)?.map_or_else(
        || refuse(format!("{} is open in a terminal.", task.key)),
        |file| Ok(Held(file)),
    )
}

/// True when the folder of a task has work in it that the user did by hand.
async fn has_hand_work(store: &Store, task_id: &str) -> Result<bool, StoreError> {
    // They are forgotten when the folder is made afresh.
    let kept = store.list_checkpoints(task_id).await?;
    let runs = store.list_task_runs(task_id).await?;
    let is_own = |r: &Run| r.model == BY_HAND_MODEL && kept.iter().any(|c| c.run_id == r.id);
    Ok(runs.iter().any(is_own))
}

/// Lets a task that was interrupted go on in its folder when the user's own work is in there. Gives the reason with which
/// it is ready then. `None` for every other task.
pub(crate) async fn keep_hand_work(
    store: &Store,
    task_id: &str,
    why: &str,
) -> Result<Option<String>, StoreError> {
    if !has_hand_work(store, task_id).await? {
        return Ok(None);
    }
    let runs = store.list_task_runs(task_id).await?;
    let last = runs.into_iter().find(|r| r.kind == RunKind::Execute);
    if last.as_ref().is_some_and(|r| r.model == BY_HAND_MODEL) {
        // No session has worked on it since, so its checks and the review are next.
        return Ok(Some(format!("{NOT_REVIEWED}. {why}")));
    }
    let resume = TaskResume {
        task_id: task_id.to_owned(),
        session_id: last.and_then(|r| r.session_id),
    };
    store.note_resume(&resume).await?;
    Ok(Some(format!("{RESUMED}. {why}")))
}

/// Moves the files that git ignores out of the folder, for example a `.env.local` that the user made there: the checks
/// must do without them, and no checkpoint has them. Gives where they are now.
async fn move_ignored(
    vcs: &impl Vcs,
    data_dir: &Path,
    tree: &Worktree,
    task: &Task,
) -> Result<Option<PathBuf>, TaskError> {
    let ignored = vcs.ignored(tree).await?;
    if ignored.is_empty() {
        return Ok(None);
    }
    let to = data_dir
        .join(FOLDER)
        .join(format!("{}-{}", task.key, now_ms()));
    for path in ignored {
        let path = path.trim_end_matches('/');
        let (from, new) = (tree.path.join(path), to.join(path));
        let moved = std::fs::create_dir_all(new.parent().unwrap_or(&to))
            .and_then(|()| std::fs::rename(&from, &new));
        moved.map_err(|e| TaskError::NotReady(format!("{path} could not be kept: {e}")))?;
    }
    Ok(Some(to))
}

/// True while the program of a session of the user still runs in its folder, also when its terminal is gone.
fn still_runs(session: &ToolSession) -> bool {
    let Some(pid) = session.pid else {
        return false;
    };
    let folder = Path::new(&session.folder).canonicalize();
    let own = std::fs::read_link(format!("/proc/{pid}/cwd"));
    matches!((folder, own), (Ok(folder), Ok(own)) if own.starts_with(&folder))
}

/// The session with which the user holds a task.
async fn held_by_user(store: &Store, task_id: &str) -> Result<Option<ToolSession>, TaskError> {
    let all = store.list_sessions(task_id).await?;
    Ok(all.into_iter().find(|s| s.holder == SessionHolder::User))
}

/// A task that the user has open. Its guard goes when this is dropped.
#[derive(Debug)]
pub struct Opened {
    /// The task as it is now.
    pub task: Task,
    /// Its folder.
    pub folder: PathBuf,
    /// What starts the session.
    pub command: Command,
    /// The entry in the database.
    session: ToolSession,
    _watched: Watched,
    _lock: File,
}

impl Opened {
    /// Notes which process works there, so that the task cannot be given back while it runs.
    pub async fn runs(&self, store: &Store, pid: u32) -> Result<(), TaskError> {
        Ok(store
            .note_process(&self.session.id, Some(pid), None)
            .await?)
    }

    /// The process has ended.
    pub async fn ended(&self, store: &Store) -> Result<(), TaskError> {
        Ok(store.note_process(&self.session.id, None, None).await?)
    }
}

/// Finds the task that the user means, by its id or its key.
async fn find(store: &Store, name: &str) -> Result<Task, TaskError> {
    let mut found = store.find_tasks(name.trim()).await?;
    match (found.pop(), found.is_empty()) {
        (None, _) => refuse(format!("There is no task {name}.")),
        (Some(task), true) => Ok(task),
        (Some(_), false) => refuse(format!(
            "Several projects have a task {name}. Open it from Lodestone's window."
        )),
    }
}

/// Gives a task to the user, and prepares its folder, its guard and the command that goes on with its session. With
/// `afresh` a new session begins, for example when the last one cannot go on.
pub async fn open(
    store: &Store,
    vcs: &impl Vcs,
    data_dir: &Path,
    programs: &Programs,
    claude: &Path,
    name: &str,
    afresh: bool,
) -> Result<Opened, TaskError> {
    let task = find(store, name).await?;
    let project = store.get_project(&task.project_id).await?;
    if project.trusted_at.is_none() {
        return Err(TaskError::NotTrusted);
    }
    if task.is_research() {
        return refuse(format!("{} changes nothing and has no folder.", task.key));
    }
    let Some(lock) = lock(data_dir, &task.id)? else {
        return refuse(format!("{} is open in another terminal.", task.key));
    };
    let folder = worktree_of(data_dir, &project, &task);
    let root = Path::new(&project.root_path);
    let there = open_folder(vcs, data_dir, &project, &task).await?;
    let held = held_by_user(store, &task.id).await?;
    if held.as_ref().is_some_and(still_runs) {
        return refuse(format!(
            "A session still works in the folder of {}.",
            task.key
        ));
    }
    let last = match &held {
        Some(held) => held.tool_session.clone(),
        // After going back to a checkpoint it remembers other files.
        None if store.get_return(&task.id).await?.is_some() => None,
        None => last_session(store, &task.id).await?,
    };
    let goes_on = last.filter(|_| !afresh && there.is_some());
    let session_id = goes_on.clone().unwrap_or_else(new_session_id);
    let session = match held {
        Some(held) => held,
        None => {
            let new = NewSession {
                task_id: task.id.clone(),
                tool: CLAUDE_CODE.into(),
                tool_session: Some(session_id.clone()),
                folder: folder.display().to_string(),
            };
            store.take_by_hand(&new).await?
        }
    };
    // From here on it is the user's.
    let tree = match there.clone() {
        Some(tree) => tree,
        None => {
            // The folder is made on the newest state of the plan. When that fails, it is made the next time.
            let branch = branch_of(store, vcs, &project, &task).await?;
            let tip = vcs.begin_in_folder(root, &branch).await?;
            let tree = vcs.add_worktree(root, &folder, &tip).await?;
            store.forget_checkpoints(&task.id).await?;
            tree
        }
    };
    keep_files(store, vcs, &tree, &task, &session, CheckpointKind::Start).await?;

    let mut text = task_text(&task);
    text += &format!(
        "\n\nIt is done when:\n{}",
        numbered(&task.acceptance_criteria)
    );
    if there.is_some() {
        text = already_begun(&text, &tree.base);
    }
    let mut spec = work_spec(&project, &task, &tree.path, String::new());
    spec.append_system_prompt = Some(format!(
        "You work together with the user on one task, in its own folder. Do what they say. Do not commit: Lodestone \
         does that when the task is given back.\n\n{text}"
    ));
    spec.resume = goes_on;
    copy_files(&project, &tree.path).await?;
    spec.env = environment(
        &project.settings,
        &tree.path,
        &vcs.push_addresses(root).await?,
    );
    let given = given_to(store, &project, &task, &tree.path).await?;
    let log = data_dir.join(FOLDER).join(format!("{}.jsonl", session.id));
    let watched = programs.watch(&mut spec, &project, &task, &log, given)?;
    store
        .note_process(&session.id, None, Some(&session_id))
        .await?;
    Ok(Opened {
        task: store.get_task(&task.id).await?,
        folder: tree.path,
        command: ClaudeRunner::new(claude).by_hand(&spec, &session_id),
        session,
        _watched: watched,
        _lock: lock,
    })
}

/// A name for a new session, in the form that Claude Code wants.
pub fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Keeps how the files are now, as a checkpoint of the task.
async fn keep_files(
    store: &Store,
    vcs: &impl Vcs,
    tree: &Worktree,
    task: &Task,
    session: &ToolSession,
    kind: CheckpointKind,
) -> Result<(), TaskError> {
    let Some(run_id) = session.run_id.clone() else {
        return Ok(());
    };
    let newest = store.list_checkpoints(&task.id).await?.pop();
    let before = newest.map(|c| c.commit_sha);
    let taken = vcs.snapshot(tree, before.as_deref()).await?;
    if before.is_some() && taken.files.is_empty() {
        return Ok(());
    }
    store
        .add_checkpoint(&NewCheckpoint {
            task_id: task.id.clone(),
            run_id,
            kind,
            attempt: task.attempts + 1,
            commit_sha: taken.commit,
            call: None,
            message: None,
            files: taken.files,
            created_at: now_ms(),
        })
        .await?;
    Ok(())
}

/// The folder in which a task is worked on, when it has one.
pub async fn folder_of(
    store: &Store,
    vcs: &impl Vcs,
    data_dir: &Path,
    task: &Task,
) -> Result<Option<PathBuf>, TaskError> {
    let project = store.get_project(&task.project_id).await?;
    let tree = open_folder(vcs, data_dir, &project, task).await?;
    Ok(tree.map(|t| t.path))
}

impl Scheduler {
    /// Takes a task back that the user worked on by hand. Its files are kept as a checkpoint first. Its work is checked
    /// and reviewed like any other, when its project goes on.
    pub async fn give_back(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        task_id: &str,
    ) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        if task.status != TaskStatus::WithYou {
            return refuse(format!(
                "{} is not with you: it is {}.",
                task.key, task.status
            ));
        }
        let open = format!(
            "The session of {} is still open in a terminal. End it there first.",
            task.key
        );
        // Held until the task is Lodestone's again, so no terminal opens it meanwhile.
        let Some(_lock) = lock(data_dir, task_id)? else {
            return refuse(open);
        };
        let session = held_by_user(&self.store, task_id).await?;
        if session.as_ref().is_some_and(still_runs) {
            return refuse(open);
        }
        let before = self.store.list_tasks(&task.project_id).await?;
        let project = self.store.get_project(&task.project_id).await?;
        let tree = open_folder(vcs, data_dir, &project, &task).await?;
        if let (Some(tree), Some(session)) = (&tree, &session) {
            let kind = CheckpointKind::ByHand;
            keep_files(&self.store, vcs, tree, &task, session, kind).await?;
        }
        let moved = match &tree {
            Some(tree) => {
                let root = Path::new(&project.root_path);
                take_copies(root, &tree.path).map_err(|e| TaskError::NotReady(e.to_string()))?;
                move_ignored(vcs, data_dir, tree, &task).await?
            }
            None => None,
        };
        let why = match (&tree, moved) {
            (Some(_), None) => format!("{NOT_REVIEWED}. You gave it back."),
            (Some(_), Some(place)) => format!(
                "{NOT_REVIEWED}. You gave it back. Files that git ignores are not part of it. They are in {} now.",
                place.display()
            ),
            (None, _) => "You gave it back, and its folder is not there any more.".to_owned(),
        };
        let summary = task.summary.as_deref().unwrap_or(BY_HAND);
        self.store.give_back(task_id, summary, &why).await?;
        self.settle(&desk, &task.project_id, &before).await?;
        // It may have to wait for another one now.
        Ok(self.store.get_task(task_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_free_again_although_a_program_that_starts_has_a_copy_of_its_lock() {
        let dir = tempfile::tempdir().unwrap();
        let file = lock(dir.path(), "t1").unwrap().unwrap();
        let copy = file.try_clone().unwrap();
        let held = Held(file);
        assert!(lock(dir.path(), "t1").unwrap().is_none());
        drop(held);
        assert!(lock(dir.path(), "t1").unwrap().is_some());
        drop(copy);
    }
}
