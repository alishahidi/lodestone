//! What the user decides about the work of a change set: to approve it, or to roll it back, for each project.

use lodestone_domain::{ChangeSet, Id, ReviewedWork, Task, TaskStatus, WorkVerdict};

use crate::change_sets::read_change_set;
use crate::tasks::move_status;
use crate::{Store, StoreError, StoreResult};

/// What the user decided to do with the commit of a task. Git changes first and the database after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Off the branch.
    RollBack,
    /// On the branch again.
    BringBack,
}

/// A decision that has begun and was not noted as done.
#[derive(Debug, Clone, PartialEq)]
pub struct Begun {
    /// The change set.
    pub change_id: Id,
    /// The task.
    pub task: Task,
    /// What was to happen.
    pub to: Move,
}

impl Store {
    /// Notes that git changes now, so that it can be finished when Lodestone is killed meanwhile. `None` when git
    /// refused, and nothing changed.
    pub async fn note_move(
        &self,
        change_id: &str,
        task_id: &str,
        to: Option<Move>,
    ) -> StoreResult<()> {
        let to = to.map(|to| match to {
            Move::RollBack => "roll_back",
            Move::BringBack => "bring_back",
        });
        sqlx::query!(
            "UPDATE change_set_parts SET deciding = ? WHERE change_set_id = ? AND task_id = ?",
            to,
            change_id,
            task_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The decisions about a project that were cut off.
    pub async fn begun_moves(&self, project_id: &str) -> StoreResult<Vec<Begun>> {
        let rows = sqlx::query!(
            r#"SELECT change_set_id, task_id AS "task_id!: String", deciding = 'roll_back' AS "is_back!: bool"
               FROM change_set_parts WHERE project_id = ? AND task_id IS NOT NULL AND deciding IS NOT NULL"#,
            project_id
        );
        let mut begun = Vec::new();
        for row in rows.fetch_all(&self.pool).await? {
            begun.push(Begun {
                change_id: row.change_set_id,
                task: self.get_task(&row.task_id).await?,
                to: match row.is_back {
                    true => Move::RollBack,
                    false => Move::BringBack,
                },
            });
        }
        Ok(begun)
    }

    /// Notes that the user approves the work of these projects. All of it or nothing: a commit that is not the one the
    /// user looked at stops everything.
    pub async fn approve_work(
        &self,
        change_id: &str,
        works: &[ReviewedWork],
    ) -> StoreResult<ChangeSet> {
        if works.is_empty() {
            return Err(StoreError::Invalid("There is nothing to approve.".into()));
        }
        for work in works {
            self.reviewed_task(change_id, work).await?;
        }
        let mut tx = self.begin_write().await?;
        for ReviewedWork { project_id, commit } in works {
            let noted = sqlx::query!(
                "UPDATE change_set_parts SET approved_commit = ?1 WHERE change_set_id = ?2 AND project_id = ?3
                 AND deciding IS NULL
                 AND task_id IN (SELECT id FROM tasks WHERE status = 'done' AND commit_sha = ?1)",
                commit,
                change_id,
                project_id
            );
            if noted.execute(&mut *tx).await?.rows_affected() == 0 {
                return Err(changed_meanwhile());
            }
        }
        let change = read_change_set(&mut tx, change_id).await?;
        tx.commit().await?;
        Ok(change)
    }

    /// The task whose work the user looked at. Refuses when that is another work now, or not all tasks are over.
    pub async fn reviewed_task(&self, change_id: &str, work: &ReviewedWork) -> StoreResult<Task> {
        let change = self.get_change_set(change_id).await?;
        let mut tasks = change.parts.iter().filter_map(|p| p.task.as_ref());
        if !tasks.all(|t| t.status.is_terminal()) {
            let why = "You can decide about the work when all of its tasks are over.";
            return Err(StoreError::Invalid(why.into()));
        }
        let task = self.task_of_part(&change, &work.project_id).await?;
        if task.status != TaskStatus::Done || task.commit_sha.as_ref() != Some(&work.commit) {
            return Err(changed_meanwhile());
        }
        Ok(task)
    }

    /// The task that the user rolled back in a project, and its commit.
    pub async fn rolled_back_task(
        &self,
        change_id: &str,
        project_id: &str,
    ) -> StoreResult<(Task, String)> {
        let change = self.get_change_set(change_id).await?;
        let task = self.task_of_part(&change, project_id).await?;
        let part = change.parts.iter().find(|p| p.project_id == project_id);
        let verdict = part.and_then(|p| p.verdict);
        match task.commit_sha.clone() {
            Some(commit) if verdict == Some(WorkVerdict::RolledBack) => Ok((task, commit)),
            _ => Err(StoreError::Invalid(format!(
                "{} is not rolled back.",
                task.key
            ))),
        }
    }

    /// Notes that the work of a task was rolled back: the task counts as skipped.
    pub async fn note_roll_back(
        &self,
        change_id: &str,
        task: &Task,
        why: &str,
    ) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "UPDATE change_set_parts SET approved_commit = NULL, rolled_back_commit = ?, rolled_back_reason = ?, deciding = NULL
             WHERE change_set_id = ? AND task_id = ?",
            task.commit_sha,
            task.status_reason,
            change_id,
            task.id
        )
        .execute(&mut *tx)
        .await?;
        move_status(&mut tx, &task.id, TaskStatus::roll_back, Some(why)).await?;
        tx.commit().await?;
        self.get_task(&task.id).await
    }

    /// Notes that the work of a task is there again: the task is done, for the same reason as before.
    pub async fn note_brought_back(&self, change_id: &str, task_id: &str) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        let reason = sqlx::query_scalar!(
            "SELECT rolled_back_reason FROM change_set_parts WHERE change_set_id = ? AND task_id = ?",
            change_id,
            task_id
        );
        let reason = reason.fetch_optional(&mut *tx).await?.flatten();
        sqlx::query!(
            "UPDATE change_set_parts SET rolled_back_commit = NULL, rolled_back_reason = NULL, deciding = NULL
             WHERE change_set_id = ? AND task_id = ?",
            change_id,
            task_id
        )
        .execute(&mut *tx)
        .await?;
        move_status(&mut tx, task_id, TaskStatus::bring_back, reason.as_deref()).await?;
        tx.commit().await?;
        self.get_task(task_id).await
    }

    async fn task_of_part(&self, change: &ChangeSet, project_id: &str) -> StoreResult<Task> {
        let part = change.parts.iter().find(|p| p.project_id == project_id);
        let id: Option<&Id> = part.and_then(|p| p.task.as_ref()).map(|t| &t.id);
        let id = id.ok_or_else(|| StoreError::not_found("task", project_id))?;
        self.get_task(id).await
    }
}

fn changed_meanwhile() -> StoreError {
    let why = "This work has changed since you looked at it. Look at it again, then decide.";
    StoreError::Invalid(why.into())
}
