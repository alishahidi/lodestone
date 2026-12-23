//! What the user decides about the finished work of a change set: a project can be rolled back alone, and brought back.

use std::path::Path;

use lodestone_domain::{ReviewedWork, Task};
use lodestone_git::Vcs;

use crate::run::{branch_of, TaskError};
use crate::schedule::{Desk, Scheduler};

impl Scheduler {
    /// Takes the commit of one project off the branch of the change set. The commit is kept, so [`Scheduler::bring_back`]
    /// can undo it. The other projects stay as they are.
    pub async fn roll_back(
        &self,
        vcs: &impl Vcs,
        change_id: &str,
        work: &ReviewedWork,
    ) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        require_unchecked(&desk, change_id)?;
        let task = self.store.reviewed_task(change_id, work).await?;
        let project = self.store.get_project(&work.project_id).await?;
        let branch = branch_of(&self.store, &task).await?;
        let _changing = self.repository.lock().await;
        let root = Path::new(&project.root_path);
        vcs.take_back(root, &branch, &work.commit, &task.id).await?;
        let short: String = work.commit.chars().take(7).collect();
        let why =
            format!("You rolled it back. Its commit {short} is kept, but it is on no branch.");
        Ok(self.store.note_roll_back(change_id, &task, &why).await?)
    }

    /// Puts the commit of a project on the branch again that was rolled back.
    pub async fn bring_back(
        &self,
        vcs: &impl Vcs,
        change_id: &str,
        project_id: &str,
    ) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        require_unchecked(&desk, change_id)?;
        let (task, commit) = self.store.rolled_back_task(change_id, project_id).await?;
        let project = self.store.get_project(project_id).await?;
        let branch = branch_of(&self.store, &task).await?;
        let _changing = self.repository.lock().await;
        let root = Path::new(&project.root_path);
        vcs.bring_back(root, &branch, &commit).await?;
        Ok(self.store.note_brought_back(change_id, &task.id).await?)
    }
}

/// While the projects are checked together, what is checked must stay the same.
fn require_unchecked(desk: &Desk, change_id: &str) -> Result<(), TaskError> {
    if desk.checks(change_id) {
        let why = "The projects are checked together now. Decide when that is over.";
        return Err(TaskError::NotReady(why.into()));
    }
    Ok(())
}
