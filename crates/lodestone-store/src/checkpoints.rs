//! What the files of a task were after the steps of its sessions.

use lodestone_domain::{Checkpoint, CheckpointKind, Id, Timestamp};

use crate::rows::{from_json, parse, to_json};
use crate::{new_id, Store, StoreResult};

/// Data for a new checkpoint. See [`Checkpoint`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCheckpoint {
    /// The task.
    pub task_id: Id,
    /// The run whose session works on it.
    pub run_id: Id,
    /// Why it is taken.
    pub kind: CheckpointKind,
    /// The attempt, counted from 1.
    pub attempt: i64,
    /// The commit with the files.
    pub commit_sha: String,
    /// The tool call after which it was taken.
    pub call: Option<String>,
    /// The last line of the session's own conversation then.
    pub message: Option<String>,
    /// The paths that changed since the checkpoint before.
    pub files: Vec<String>,
    /// When the files were like this.
    pub created_at: Timestamp,
}

struct CheckpointRow {
    id: String,
    task_id: String,
    run_id: String,
    kind: String,
    attempt: i64,
    commit_sha: String,
    call: Option<String>,
    message: Option<String>,
    files: String,
    created_at: i64,
}

impl CheckpointRow {
    fn into_domain(self) -> StoreResult<Checkpoint> {
        Ok(Checkpoint {
            kind: parse(&self.kind)?,
            files: from_json("checkpoints.files", &self.files)?,
            id: self.id,
            task_id: self.task_id,
            run_id: self.run_id,
            attempt: self.attempt,
            commit_sha: self.commit_sha,
            call: self.call,
            message: self.message,
            created_at: self.created_at,
        })
    }
}

impl Store {
    /// Keeps a checkpoint of a task. It is the newest one from then on.
    pub async fn add_checkpoint(&self, new: &NewCheckpoint) -> StoreResult<Checkpoint> {
        let id = new_id();
        let kind = new.kind.as_str();
        let files = to_json("checkpoints.files", &new.files)?;
        sqlx::query!(
            "INSERT INTO checkpoints (id, task_id, run_id, kind, attempt, commit_sha, call, message,
                files, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            id,
            new.task_id,
            new.run_id,
            kind,
            new.attempt,
            new.commit_sha,
            new.call,
            new.message,
            files,
            new.created_at
        )
        .execute(&self.pool)
        .await?;
        let new = new.clone();
        Ok(Checkpoint {
            id,
            task_id: new.task_id,
            run_id: new.run_id,
            kind: new.kind,
            attempt: new.attempt,
            commit_sha: new.commit_sha,
            call: new.call,
            message: new.message,
            files: new.files,
            created_at: new.created_at,
        })
    }

    /// The checkpoints of a task in the order they were taken, the oldest first.
    pub async fn list_checkpoints(&self, task_id: &str) -> StoreResult<Vec<Checkpoint>> {
        // Not by time: several can be of the same moment, and a clock can be set back.
        let rows = sqlx::query_as!(
            CheckpointRow,
            "SELECT id, task_id, run_id, kind, attempt, commit_sha, call, message, files, created_at
             FROM checkpoints WHERE task_id = ? ORDER BY rowid",
            task_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(CheckpointRow::into_domain).collect()
    }

    /// Forgets the checkpoints of a task, because its folder is made afresh.
    pub async fn forget_checkpoints(&self, task_id: &str) -> StoreResult<()> {
        sqlx::query!("DELETE FROM checkpoints WHERE task_id = ?", task_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::{NewRun, NewTask};
    use lodestone_domain::RunKind;

    /// A task with a run, and what its first checkpoint would be.
    pub(crate) async fn seed(store: &Store) -> NewCheckpoint {
        let project = seed_project(store).await;
        let new = NewTask {
            project_id: project.id.clone(),
            title: "Add a rate".into(),
            ..Default::default()
        };
        let task = store.create_task(&new).await.unwrap();
        let run = NewRun {
            project_id: project.id,
            task_id: Some(task.id.clone()),
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = store.create_run(&run).await.unwrap();
        NewCheckpoint {
            task_id: task.id,
            run_id: run.id,
            kind: CheckpointKind::Start,
            attempt: 1,
            commit_sha: "a".repeat(40),
            call: None,
            message: None,
            files: Vec::new(),
            created_at: 1_000,
        }
    }

    #[tokio::test]
    async fn checkpoints_come_back_whole_and_in_the_order_they_were_taken() {
        let (store, _dir) = temp_store().await;
        let start = seed(&store).await;
        let mut taken = vec![store.add_checkpoint(&start).await.unwrap()];
        for number in 1..=20 {
            let edit = NewCheckpoint {
                kind: CheckpointKind::Edit,
                commit_sha: format!("{number:040}"),
                call: Some(format!("toolu_{number}")),
                message: Some(format!("line-{number}")),
                files: vec!["src/a\nb.rs".into(), format!("é{number}.md")],
                // The clock was set back, and then stood still.
                created_at: 500,
                ..start.clone()
            };
            taken.push(store.add_checkpoint(&edit).await.unwrap());
        }
        let listed = store.list_checkpoints(&start.task_id).await.unwrap();
        assert_eq!(listed, taken);
        assert_eq!(listed[1].files, ["src/a\nb.rs", "é1.md"]);

        store.forget_checkpoints("another").await.unwrap();
        assert_eq!(
            listed,
            store.list_checkpoints(&start.task_id).await.unwrap()
        );
        store.forget_checkpoints(&start.task_id).await.unwrap();
        assert!(store
            .list_checkpoints(&start.task_id)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn they_go_with_their_task() {
        let (store, _dir) = temp_store().await;
        let start = seed(&store).await;
        store.add_checkpoint(&start).await.unwrap();
        let project = store.get_task(&start.task_id).await.unwrap().project_id;
        store.delete_project(&project).await.unwrap();
        let query = "SELECT COUNT(*) FROM checkpoints";
        let left: i64 = sqlx::query_scalar(query)
            .fetch_one(store.pool())
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
