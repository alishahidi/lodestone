//! What the user decides about the finished work of a change set: a project can be rolled back alone, and brought back.

use std::path::Path;

use lodestone_domain::{Project, ReviewedWork, Task};
use lodestone_git::Vcs;
use lodestone_store::{Move, Store, StoreError};

use crate::run::{is_there, place_of, Place, TaskError};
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
        let _changing = self.repository.lock().await;
        let to = Move::RollBack;
        begin(
            &self.store,
            vcs,
            &project,
            change_id,
            &task,
            &work.commit,
            to,
        )
        .await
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
        let _changing = self.repository.lock().await;
        let to = Move::BringBack;
        begin(&self.store, vcs, &project, change_id, &task, &commit, to).await
    }
}

/// Notes what is to happen, and does it.
async fn begin(
    store: &Store,
    vcs: &impl Vcs,
    project: &Project,
    change_id: &str,
    task: &Task,
    commit: &str,
    to: Move,
) -> Result<Task, TaskError> {
    store.note_move(change_id, &task.id, Some(to)).await?;
    let moved = move_commit(store, vcs, project, task, commit, to).await;
    // An earlier try could have got through git and no further. Then the decision stays open.
    let root = Path::new(&project.root_path);
    let was_there = to == Move::RollBack;
    let place = place_of(store, task).await?;
    let is_there = is_there(vcs, root, &place, &task.id, commit);
    if moved.is_err() && is_there.await.ok() == Some(was_there) {
        store.note_move(change_id, &task.id, None).await?;
    }
    moved?;
    Ok(note_moved(store, change_id, task, commit, to).await?)
}

async fn move_commit(
    store: &Store,
    vcs: &impl Vcs,
    project: &Project,
    task: &Task,
    commit: &str,
    to: Move,
) -> Result<(), TaskError> {
    let place = place_of(store, task).await?;
    let (root, id) = (Path::new(&project.root_path), &task.id);
    match (to, &place) {
        (Move::RollBack, Place::Branch(b)) => vcs.take_back(root, b, commit, id).await?,
        (Move::BringBack, Place::Branch(b)) => vcs.bring_back(root, b, commit).await?,
        (Move::RollBack, Place::Folder(b)) => vcs.take_out_of_folder(root, b, id, commit).await?,
        (Move::BringBack, Place::Folder(b)) => vcs.put_back_in_folder(root, b, id, commit).await?,
    }
    Ok(())
}

async fn note_moved(
    store: &Store,
    change_id: &str,
    task: &Task,
    commit: &str,
    to: Move,
) -> Result<Task, StoreError> {
    if to == Move::BringBack {
        return store.note_brought_back(change_id, &task.id).await;
    }
    let short: String = commit.chars().take(7).collect();
    let why = format!("You rolled it back. Its commit {short} is kept, but it is on no branch.");
    store.note_roll_back(change_id, task, &why).await
}

/// Finishes what the user decided when Lodestone was killed in the middle of it. Git does nothing twice. While git
/// refuses, the decision stays open, and nobody can approve that work.
pub(crate) async fn finish_moves(
    store: &Store,
    vcs: &impl Vcs,
    project: &Project,
) -> Result<(), StoreError> {
    for begun in store.begun_moves(&project.id).await? {
        let (task, to) = (&begun.task, begun.to);
        let Some(commit) = task.commit_sha.as_deref() else {
            continue;
        };
        if let Err(e) = move_commit(store, vcs, project, task, commit, to).await {
            tracing::warn!(task = task.key, error = %e, "a decision about a commit was not finished");
            continue;
        }
        note_moved(store, &begun.change_id, task, commit, to).await?;
    }
    Ok(())
}

/// While the projects are checked together, what is checked must stay the same.
fn require_unchecked(desk: &Desk, change_id: &str) -> Result<(), TaskError> {
    if desk.checks(change_id) {
        let why = "The projects are checked together now. Decide when that is over.";
        return Err(TaskError::NotReady(why.into()));
    }
    Ok(())
}
