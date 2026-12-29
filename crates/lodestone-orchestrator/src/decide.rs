//! What a person decides about a task: to leave it out, or that it is done as it is. And what they
//! look at before that: the change it made.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::verify::Check;
use lodestone_domain::{Project, Task, TaskStatus};
use lodestone_git::{Git, GitError, InFolder, Merged, Vcs, Worktree};
use lodestone_store::Store;

use crate::by_hand::hold;
use crate::commands::{copy_files, environment};
use crate::context::documents;
use crate::run::research::publish;
use crate::run::{
    branch_of, message, same_lines, waits_for_folder, worktree_of, worktrees_of, TaskError,
    MAX_MOVES,
};
use crate::schedule::{Desk, Scheduler};
use crate::verify::Before;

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

    /// Work that is not committed belongs to the branch that is checked out: the files are there. So a plan follows when the
    /// user takes its work to another branch, here or in a terminal. `from` is the branch that Lodestone itself just left.
    /// Then the work counts also when the user changed it since.
    pub async fn follow_folder(
        &self,
        project_id: &str,
        from: Option<&str>,
    ) -> Result<(), TaskError> {
        let project = self.store.get_project(project_id).await?;
        let root = Path::new(&project.root_path);
        let folder = Git.folder(root).await?;
        let Some(here) = folder.branch else {
            return Ok(());
        };
        // The window asks every few seconds, and reading all changed files takes a moment.
        let mut followed = self.followed.lock().await;
        let seen = (here.clone(), folder.changed);
        if folder.changed == 0 || (from.is_none() && followed.get(project_id) == Some(&seen)) {
            return Ok(());
        }
        let mut plans = Vec::new();
        for task in self.store.list_tasks(project_id).await? {
            let (Some(plan), Some(commit)) = (&task.milestone_id, &task.commit_sha) else {
                continue;
            };
            let branch = self.store.branch_for_task(&task).await?;
            if task.status == TaskStatus::Done && !branch.is_empty() && branch != here {
                let least = match from == Some(branch.as_str()) {
                    true => InFolder::Changed,
                    false => InFolder::AsItWas,
                };
                plans.push((plan.clone(), commit.clone(), least));
            }
        }
        if plans.is_empty() {
            return Ok(());
        }
        let _changing = self.repository.lock().await;
        let commits: Vec<String> = plans.iter().map(|p| p.1.clone()).collect();
        let found = Git.not_committed(root, &here, &commits).await?;
        for ((plan, _, least), is) in plans.iter().zip(found) {
            if is >= *least {
                self.store.move_plan(plan, &here).await?;
            }
        }
        followed.insert(project_id.to_owned(), seen);
        Ok(())
    }

    /// Brings work that passed every check into the user's folder, when that is back on its branch. Gives the tasks that are
    /// done now. What somebody changed since the checks waits for a decision of the user.
    pub async fn land_waiting(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        project_id: &str,
    ) -> Result<Vec<Task>, TaskError> {
        let all = self.store.list_tasks(project_id).await?;
        let mut done = Vec::new();
        if !all.iter().any(waits_for_folder) {
            return Ok(done);
        }
        let project = self.store.get_project(project_id).await?;
        let Some(here) = vcs.current_branch(Path::new(&project.root_path)).await? else {
            return Ok(done);
        };
        for task in all.iter().filter(|t| waits_for_folder(t)) {
            if self.store.branch_for_task(task).await? != here {
                continue;
            }
            match self.land_one(vcs, data_dir, &project, &task.id).await {
                Ok(landed) => done.extend(landed),
                // It waits on, and the user can still decide.
                Err(e) => tracing::debug!(task = task.key, error = %e, "work still waits"),
            }
        }
        Ok(done)
    }

    async fn land_one(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        project: &Project,
        task_id: &str,
    ) -> Result<Option<Task>, TaskError> {
        let desk = self.desk.lock().await;
        let _hold = hold(data_dir, &self.store.get_task(task_id).await?)?;
        let (_, task) = self.undecided(&desk, task_id, TaskStatus::Done).await?;
        let Some(checked) = task.commit_sha.clone().filter(|_| waits_for_folder(&task)) else {
            return Ok(None);
        };
        let root = Path::new(&project.root_path);
        let Some(mut tree) = work_in_folder(vcs, data_dir, project, &task).await? else {
            return Ok(None);
        };
        // Only what was checked comes by itself.
        if vcs.peek(&tree).await? != vcs.show(root, &checked).await? {
            return Ok(None);
        }
        let before = self.store.list_tasks(&project.id).await?;
        let branch = self.store.branch_for_task(&task).await?;
        let changing = self.repository.lock().await;
        let mut landed = None;
        for _ in 0..=MAX_MOVES {
            match vcs.land(root, &tree, &branch, &task.id).await? {
                Merged::Done(commit) => {
                    landed = Some(commit);
                    break;
                }
                Merged::Moved(moved) => {
                    tree = moved;
                    // Noted first, so that it is known as the checked one the next time.
                    let commit = vcs.head(&tree.path).await?;
                    self.store
                        .set_task_result(task_id, task.summary.as_deref(), Some(&commit))
                        .await?;
                }
                Merged::Conflict(files) => {
                    let why = same_lines(&files);
                    self.store
                        .set_task_status(task_id, TaskStatus::NeedsHuman, Some(&why))
                        .await?;
                    return Ok(None);
                }
            }
        }
        drop(changing);
        let Some(commit) = landed else {
            return Ok(None);
        };
        self.store
            .set_task_result(task_id, task.summary.as_deref(), Some(&commit))
            .await?;
        let why = match task.way.has_checks() {
            true => {
                "It passed every check, and came into your folder when you were back on its branch."
            }
            false => "It came into your folder when you were back on its branch.",
        };
        let done = self
            .store
            .set_task_status(task_id, TaskStatus::Done, Some(why))
            .await?;
        self.tidy(vcs, data_dir, project, &task).await;
        self.settle(&desk, &project.id, &before).await?;
        self.wake_waiting(&desk, task_id).await?;
        Ok(Some(done))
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
        let project = self.store.get_project(&task.project_id).await?;
        match task.commit_sha.clone() {
            Some(commit) if task.status == status => {
                let branch = self.store.branch_for_task(&task).await?;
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
        let branch = branch_of(&self.store, vcs, project, task).await?;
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
        let summary = task.summary.as_deref().unwrap_or(ACCEPTED);
        let has_rules = !project.settings.branches.rules.trim().is_empty();
        let message = message(task, summary, has_rules && task.summary.is_some());
        vcs.commit(&tree, &message).await?;
        for _ in 0..=MAX_MOVES {
            match vcs.land(root, &tree, &branch, &task.id).await? {
                Merged::Done(commit) => return Ok(Some(commit)),
                Merged::Moved(moved) => tree = moved,
                Merged::Conflict(files) => {
                    let why = format!(
                        "{} cannot be marked as done. {} Try it again, so it starts from the newest state.",
                        task.key,
                        same_lines(&files)
                    );
                    return Err(TaskError::NotReady(why));
                }
            }
        }
        let why = "What is there keeps changing. Pause the project, then try this again.";
        Err(TaskError::NotReady(why.into()))
    }

    /// Runs the project's own commands on a commit that is on no branch, in a folder of its own. `name` is that of the folder:
    /// two that run at the same time need two names, because each begins with an empty folder.
    pub async fn try_commit(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        project: &Project,
        (name, commit): (&str, &str),
        limit: Duration,
    ) -> Result<Vec<Check>, TaskError> {
        let root = Path::new(&project.root_path);
        let folder = worktrees_of(data_dir, project).join(name);
        let changing = self.repository.lock().await;
        let tree = vcs.add_worktree(root, &folder, commit).await?;
        let remotes = vcs.push_addresses(root).await?;
        drop(changing);
        let checks = async {
            copy_files(project, &tree.path).await?;
            let env = environment(&project.settings, &tree.path, &remotes);
            Ok(Before::look(project, &tree.path, false, env, limit)
                .await
                .checks)
        };
        let checks = checks.await;
        let _changing = self.repository.lock().await;
        if let Err(e) = vcs.remove_worktree(root, &tree.path).await {
            tracing::warn!(error = %e, "a worktree was not removed");
        }
        checks
    }

    /// Opens a commit that is on no branch in a folder of its own with this name, to read it there.
    pub async fn open_commit(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        project: &Project,
        (name, commit): (&str, &str),
    ) -> Result<Worktree, TaskError> {
        let folder = worktrees_of(data_dir, project).join(name);
        let _changing = self.repository.lock().await;
        let root = Path::new(&project.root_path);
        Ok(vcs.add_worktree(root, &folder, commit).await?)
    }

    /// Removes such a folder.
    pub async fn close_commit(&self, vcs: &impl Vcs, project: &Project, tree: &Worktree) {
        let _changing = self.repository.lock().await;
        let root = Path::new(&project.root_path);
        if let Err(e) = vcs.remove_worktree(root, &tree.path).await {
            tracing::warn!(error = %e, "a worktree was not removed");
        }
    }

    /// The rules of a project, as a session is told them.
    pub async fn rules_text(&self, project: &Project) -> Result<String, TaskError> {
        Ok(documents(&self.store, project).await?.0.text)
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
