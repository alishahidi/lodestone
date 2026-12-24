//! What a person decides about a task: to leave it out, or that it is done as it is. And what they
//! look at before that: the change it made.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::{Project, Task, TaskStatus};
use lodestone_git::{GitError, Merged, Vcs, Worktree};
use lodestone_store::Store;

use crate::by_hand::hold;
use crate::run::research::publish;
use crate::run::{bring, message, place_of, same_lines, worktree_of, Place, TaskError, MAX_MOVES};
use crate::schedule::{Desk, Scheduler};

/// How often a folder is looked for when git fails, and the pause in between.
const LOOKS: u32 = 6;
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// What the next tasks are told about a task without a summary of its own.
const ACCEPTED: &str = "A person looked at this change and accepted it.";
const DONE_BY_HAND: &str = "A person marked this as done. Lodestone changed nothing for it.";

/// The change of a task as a patch: its commit, or what is in its folder now. `None` when it has
/// neither.
pub async fn patch_of(
    store: &Store,
    vcs: &impl Vcs,
    data_dir: &Path,
    task: &Task,
) -> Result<Option<String>, TaskError> {
    let project = store.get_project(&task.project_id).await?;
    if task.status == TaskStatus::Done {
        let Some(commit) = &task.commit_sha else {
            return Ok(None);
        };
        return Ok(Some(vcs.show(Path::new(&project.root_path), commit).await?));
    }
    match work_in_folder(vcs, data_dir, &project, task).await? {
        Some(tree) => Ok(Some(vcs.peek(&tree).await?)),
        None => Ok(None),
    }
}

/// The folder with the task's work. One that is ready again starts from nothing, so what is left
/// of an earlier try does not count.
pub(crate) async fn work_in_folder(
    vcs: &impl Vcs,
    data_dir: &Path,
    project: &Project,
    task: &Task,
) -> Result<Option<Worktree>, TaskError> {
    use TaskStatus::{Failed, InProgress, NeedsHuman, Paused, Verifying, WithYou};
    if !matches!(
        task.status,
        InProgress | Verifying | Failed | NeedsHuman | Paused | WithYou
    ) {
        return Ok(None);
    }
    open_folder(vcs, data_dir, project, task).await
}

/// The folder of a task, whatever is in it.
pub(crate) async fn open_folder(
    vcs: &impl Vcs,
    data_dir: &Path,
    project: &Project,
    task: &Task,
) -> Result<Option<Worktree>, TaskError> {
    let folder = worktree_of(data_dir, project, task);
    let root = Path::new(&project.root_path);
    for _ in 1..LOOKS {
        match vcs.open_worktree(root, &folder).await {
            // Git makes the folder of another task right now, and stumbles over its lock.
            Err(GitError::Failed { .. }) => tokio::time::sleep(LOOK_AGAIN).await,
            done => return Ok(done?),
        }
    }
    Ok(vcs.open_worktree(root, &folder).await?)
}

impl Scheduler {
    /// Leaves a task out. What waits for it can start without it.
    pub async fn skip(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        task_id: &str,
    ) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let _hold = hold(data_dir, &self.store.get_task(task_id).await?)?;
        let (project, task) = self.undecided(&desk, task_id, TaskStatus::Skipped).await?;
        let before = self.store.list_tasks(&project.id).await?;
        let skipped = self
            .store
            .set_task_status(task_id, TaskStatus::Skipped, None);
        let skipped = skipped.await?;
        self.tidy(vcs, data_dir, &project, &task).await;
        self.settle(&desk, &project.id, &before).await?;
        self.wake_waiting(&desk, task_id).await?;
        Ok(skipped)
    }

    /// Takes a task as done, because a person says so. What is in its folder goes where
    /// finished work goes, although the verifier did not accept it.
    pub async fn accept(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        task_id: &str,
    ) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let _hold = hold(data_dir, &self.store.get_task(task_id).await?)?;
        let (project, task) = self.undecided(&desk, task_id, TaskStatus::Done).await?;
        let before = self.store.list_tasks(&project.id).await?;
        let tree = work_in_folder(vcs, data_dir, &project, &task).await?;
        let commit = match tree {
            Some(tree) => self.keep(vcs, &project, &task, tree).await?,
            None => None,
        };
        // A person may accept a result that the review did not.
        let note = match task.is_research() {
            true => self.store.research_note(task_id).await?,
            false => None,
        };
        if let Some(note) = &note {
            publish(&self.store, &project, &task, note).await?;
        }
        let found = note.as_ref().map(|n| n.summary.as_str());
        let summary = found.or(task.summary.as_deref()).unwrap_or(match commit {
            Some(_) => ACCEPTED,
            None => DONE_BY_HAND,
        });
        self.store
            .set_task_result(task_id, Some(summary), commit.as_deref())
            .await?;
        let why = "You marked it as done.";
        let done = self
            .store
            .set_task_status(task_id, TaskStatus::Done, Some(why));
        let done = done.await?;
        self.tidy(vcs, data_dir, &project, &task).await;
        self.settle(&desk, &project.id, &before).await?;
        self.wake_waiting(&desk, task_id).await?;
        Ok(done)
    }

    /// Takes the finished work of a task out of the user's folder again. Their own edits stay, and its commit is kept.
    pub async fn take_out(&self, vcs: &impl Vcs, task_id: &str) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let (project, task, branch, commit) = self.in_folder(task_id, TaskStatus::Done).await?;
        let before = self.store.list_tasks(&project.id).await?;
        let root = Path::new(&project.root_path);
        let changing = self.repository.lock().await;
        vcs.take_out_of_folder(root, &branch, &task.id, &commit)
            .await?;
        drop(changing);
        let why = "You took it out of your folder. Its work is kept, so you can put it back.";
        let task = self.store.note_taken_out(task_id, why).await?;
        self.settle(&desk, &project.id, &before).await?;
        Ok(task)
    }

    /// Puts work into the user's folder again that was taken out.
    pub async fn put_in_again(&self, vcs: &impl Vcs, task_id: &str) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let (project, task, branch, commit) = self.in_folder(task_id, TaskStatus::Skipped).await?;
        let before = self.store.list_tasks(&project.id).await?;
        let root = Path::new(&project.root_path);
        let changing = self.repository.lock().await;
        vcs.put_back_in_folder(root, &branch, &task.id, &commit)
            .await?;
        drop(changing);
        let task = self.store.note_put_back(task_id).await?;
        self.settle(&desk, &project.id, &before).await?;
        Ok(task)
    }

    /// A task with this status whose finished work is for the user's folder: its project, its branch and its commit.
    async fn in_folder(
        &self,
        task_id: &str,
        status: TaskStatus,
    ) -> Result<(Project, Task, String, String), TaskError> {
        let task = self.store.get_task(task_id).await?;
        let place = place_of(&self.store, &task).await?;
        let project = self.store.get_project(&task.project_id).await?;
        match (place, task.commit_sha.clone()) {
            (Place::Folder(branch), Some(commit)) if task.status == status => {
                Ok((project, task, branch, commit))
            }
            _ => Err(TaskError::NotReady(format!(
                "{} has no finished work for that in your folder.",
                task.key
            ))),
        }
    }

    /// The task, when nobody works on it and it can get this status.
    async fn undecided(
        &self,
        desk: &Desk,
        task_id: &str,
        to: TaskStatus,
    ) -> Result<(Project, Task), TaskError> {
        let task = self.store.get_task(task_id).await?;
        let refuse = |why: String| Err(TaskError::NotReady(format!("{} {why}", task.key)));
        if desk.works_on(&task) {
            return refuse("is being worked on. Stop it first.".into());
        }
        let back = self.store.get_return(task_id).await?;
        if to == TaskStatus::Done && back.is_some_and(|b| !b.put_back) {
            let why =
                "has files of two checkpoints: they could not all be put back. Go back once more.";
            return refuse(why.into());
        }
        if task.status == to || !task.status.can_transition_to(to) {
            return refuse(format!("cannot become {to}: it is {}.", task.status));
        }
        Ok((self.store.get_project(&task.project_id).await?, task))
    }

    /// Brings what is in the folder to its place, and gives the commit. `None` when
    /// nothing is there.
    async fn keep(
        &self,
        vcs: &impl Vcs,
        project: &Project,
        task: &Task,
        mut tree: Worktree,
    ) -> Result<Option<String>, TaskError> {
        let root = Path::new(&project.root_path);
        let place = place_of(&self.store, task).await?;
        let _changing = self.repository.lock().await;
        let changes = vcs.collect(&tree).await?;
        if changes.is_empty() {
            return Ok(None);
        }
        if let Some(inner) = changes.iter().find(|c| c.is_repository) {
            let why = "is a repository of its own, so its files would be lost";
            let why = format!("{} cannot be kept: {} {why}.", task.key, inner.path);
            return Err(TaskError::NotReady(why));
        }
        // The person may have deleted the branch, for example after merging it.
        if let Place::Branch(branch) = &place {
            vcs.open_branch(root, branch).await?;
        }
        let summary = task.summary.as_deref().unwrap_or(ACCEPTED);
        let has_rules = !project.settings.branches.rules.trim().is_empty();
        let message = message(task, summary, has_rules && task.summary.is_some());
        vcs.commit(&tree, &message).await?;
        for _ in 0..=MAX_MOVES {
            match bring(vcs, root, &tree, &place, &task.id).await? {
                Merged::Done(commit) => return Ok(Some(commit)),
                Merged::Moved(moved) => tree = moved,
                Merged::Conflict(files) => {
                    let why = format!(
                        "{} cannot be marked as done. {} Try it again, so it starts from the newest state.",
                        task.key,
                        same_lines(&place, &files)
                    );
                    return Err(TaskError::NotReady(why));
                }
            }
        }
        let why = "What is there keeps changing. Pause the project, then try this again.";
        Err(TaskError::NotReady(why.into()))
    }

    /// Removes the task's folder. What was in it is kept in git.
    async fn tidy(&self, vcs: &impl Vcs, data_dir: &Path, project: &Project, task: &Task) {
        if let Err(e) = self.store.forget_going_on(&task.id).await {
            tracing::warn!(error = %e, "how a task was to go on was not forgotten");
        }
        let _changing = self.repository.lock().await;
        let folder = worktree_of(data_dir, project, task);
        let root = Path::new(&project.root_path);
        if let Err(e) = vcs.remove_worktree(root, &folder).await {
            tracing::warn!(error = %e, "a worktree was not removed");
        }
    }
}
