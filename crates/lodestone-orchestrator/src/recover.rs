//! Puts right what a killed or closed Lodestone left behind. Runs once, before anything starts.
//!
//! The programs of the last time are gone already: see `lodestone-runner`'s watcher. What is left
//! are runs and tasks that look as if somebody worked on them, and their folders.

use std::path::Path;

use lodestone_domain::{readiness, Project, ProjectStatus, Task, TaskStatus};
use lodestone_git::Vcs;
use lodestone_store::{Store, StoreError};

use crate::by_hand::{keep_hand_work, lock};
use crate::goback::put_back;
use crate::guard::{remove_skills, SKILLS_FOLDER, WATCH_FILES};
use crate::review::finish_moves;
use crate::run::{is_not_reviewed, waits_for_review, worktree_of, worktrees_of, WITH_WORK};
use crate::schedule::CLOSED;
use crate::together::{discard, TOGETHER};

/// Marks interrupted runs, makes their tasks ready again, or done when their commit is on the
/// branch, and removes their folders; what was in those is kept in git. Projects that were worked
/// on are paused: nothing is spent until the user resumes them.
pub async fn recover(store: &Store, vcs: &impl Vcs, data_dir: &Path) -> Result<(), StoreError> {
    remove_watch_files(&data_dir.join("runs"));
    store.let_go_of_sessions().await?;
    let interrupted = store.mark_interrupted_runs().await?;
    if !interrupted.is_empty() {
        tracing::warn!(runs = interrupted.len(), "Lodestone was closed during runs");
    }
    let mut all = Vec::new();
    for workspace in store.list_workspaces().await? {
        all.extend(store.list_projects(&workspace.id).await?);
    }
    for project in &all {
        recover_project(store, vcs, data_dir, project).await?;
        finish_moves(store, vcs, project).await?;
    }
    let together = data_dir.join(TOGETHER);
    if together.exists() {
        discard(vcs, &all, &together).await;
    }
    Ok(())
}

/// Removes what sessions were watched with. The logs beside it stay.
fn remove_watch_files(folder: &Path) {
    let Ok(files) = std::fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten().map(|entry| entry.path()) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if name.ends_with(&format!(".{SKILLS_FOLDER}")) && file.is_dir() {
            remove_skills(&file);
            continue;
        }
        if !WATCH_FILES.iter().any(|end| name.ends_with(end)) {
            continue;
        }
        if let Err(e) = std::fs::remove_file(&file) {
            tracing::warn!(file = %file.display(), error = %e, "a file of a session was not removed");
        }
    }
}

async fn recover_project(
    store: &Store,
    vcs: &impl Vcs,
    data_dir: &Path,
    project: &Project,
) -> Result<(), StoreError> {
    for task in store.list_tasks(&project.id).await? {
        finish_going_back(store, vcs, data_dir, project, &task).await?;
    }
    for task in store.list_tasks(&project.id).await? {
        // `failed` lasts only between two attempts.
        if task.status.is_active() || task.status == TaskStatus::Failed {
            recover_task(store, vcs, project, &task).await?;
        }
    }
    let tasks = store.list_tasks(&project.id).await?;
    if project.status == ProjectStatus::Running {
        let (to, reason) = if readiness::all_finished(&tasks) {
            (ProjectStatus::Completed, None)
        } else {
            (ProjectStatus::Paused, Some(CLOSED))
        };
        store.set_project_status(&project.id, to, reason).await?;
    }
    // A person may want to look at what is in these, or the work goes on there.
    let waits = |t: &&Task| {
        matches!(
            t.status,
            TaskStatus::NeedsHuman | TaskStatus::Paused | TaskStatus::WithYou
        ) || waits_for_review(t)
            || (t.status == TaskStatus::Todo && is_not_reviewed(t.status_reason.as_deref()))
    };
    let mut keep: Vec<&str> = tasks.iter().filter(waits).map(|t| t.id.as_str()).collect();
    let can_go_on = |t: &&Task| matches!(t.status, TaskStatus::Ready | TaskStatus::Todo);
    for task in tasks.iter().filter(can_go_on) {
        // It was resumed, or goes on from a checkpoint.
        if store.is_to_go_on(&task.id).await? {
            keep.push(&task.id);
        }
    }
    // A terminal can have taken one meanwhile: it is another program.
    let with_you = store.tasks_with_you().await?;
    keep.extend(with_you.iter().map(|(id, _)| id.as_str()));
    remove_worktrees(vcs, data_dir, project, &keep).await;
    Ok(())
}

/// Puts the files of a task back to its checkpoint when Lodestone was closed in the middle of that.
async fn finish_going_back(
    store: &Store,
    vcs: &impl Vcs,
    data_dir: &Path,
    project: &Project,
    task: &Task,
) -> Result<(), StoreError> {
    let back = store.get_return(&task.id).await?;
    let Some(back) = back.filter(|b| !b.put_back) else {
        return Ok(());
    };
    let folder = worktree_of(data_dir, project, task);
    let tree = vcs.open_worktree(Path::new(&project.root_path), &folder);
    let done = match tree.await {
        Ok(Some(tree)) => put_back(store, vcs, &tree, &back).await,
        // It starts from nothing then.
        Ok(None) => return Ok(()),
        Err(e) => Err(e.into()),
    };
    if let Err(e) = done {
        tracing::warn!(task = task.key, error = %e, "the files of a task were not all put back");
    }
    Ok(())
}

async fn recover_task(
    store: &Store,
    vcs: &impl Vcs,
    project: &Project,
    task: &Task,
) -> Result<(), StoreError> {
    let commit = task.commit_sha.as_deref();
    if let Some(commit) = commit.filter(|_| task.status == TaskStatus::Verifying) {
        let root = Path::new(&project.root_path);
        let (_, in_folder) = store.place_for_task(task).await?;
        let is_there = match in_folder {
            true => vcs.has_landed(root, &task.id, commit).await,
            false => vcs.is_on_a_branch(root, commit).await,
        };
        match is_there {
            Ok(true) => {
                store.increment_task_attempts(&task.id).await?;
                let done = TaskStatus::Done;
                store.set_task_status(&task.id, done, None).await?;
                return Ok(());
            }
            Ok(false) => {}
            Err(e) => {
                let reason = format!(
                    "Lodestone was closed while it finished this task, and could not look whether all \
                     of its commit {commit} got to its place. {e}"
                );
                let to = TaskStatus::NeedsHuman;
                store.set_task_status(&task.id, to, Some(&reason)).await?;
                return Ok(());
            }
        }
    }
    let reason = "Lodestone was closed while it worked on this task.";
    let mut own = keep_hand_work(store, &task.id, reason).await?;
    let resumed = store.get_resume(&task.id).await?;
    if own.is_none() && resumed.is_some_and(|r| r.session_id.is_none()) {
        // It went on with the work of its last try, which is still there.
        own = Some(format!("{WITH_WORK} {reason}"));
    }
    if own.is_none() {
        store.set_task_result(&task.id, None, None).await?;
    }
    let (ready, reason) = (TaskStatus::Ready, own.as_deref().unwrap_or(reason));
    store.set_task_status(&task.id, ready, Some(reason)).await?;
    Ok(())
}

/// Removes the folders of a project's tasks, but not those named in `keep`. What was in them is
/// kept in git. One that cannot be removed or that is open in a terminal stays, and the log says why.
pub async fn remove_worktrees(vcs: &impl Vcs, data_dir: &Path, project: &Project, keep: &[&str]) {
    let Ok(folders) = std::fs::read_dir(worktrees_of(data_dir, project)) else {
        return;
    };
    for folder in folders.flatten().map(|entry| entry.path()) {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        if keep.contains(&name.as_ref()) {
            continue;
        }
        // Beside the folder of a task there can be a clean one, `<id>.before`.
        let task_id = name.split('.').next().unwrap_or_default();
        let Ok(Some(_lock)) = lock(data_dir, task_id) else {
            tracing::warn!(folder = %folder.display(), "a worktree stays, because it is open");
            continue;
        };
        let root = Path::new(&project.root_path);
        if let Err(e) = vcs.remove_worktree(root, &folder).await {
            tracing::warn!(folder = %folder.display(), error = %e, "a worktree was not removed");
        }
    }
}
