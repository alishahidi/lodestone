//! Tasks whose files were put back to a checkpoint and that did not go on yet.

use lodestone_domain::{GoBack, Id, Timestamp};
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::project_messages::take_back_after;
use crate::rows::parse;
use crate::{now_ms, Store, StoreResult};

/// A way back to a checkpoint. It ends when the next session has begun there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskReturn {
    /// The task.
    pub task_id: Id,
    /// Where its files are now.
    pub checkpoint_id: Id,
    /// How it goes on.
    pub how: GoBack,
    /// The commit with the files as the last session knows them.
    pub known_sha: String,
    /// The snapshot with the files as they were before they went back.
    pub from_sha: String,
    /// When it began.
    pub created_at: Timestamp,
    /// False when the files may not all be back.
    pub put_back: bool,
}

impl Store {
    /// Notes where the files of a task are about to be put, before anything is changed. `words` are
    /// its new description. A way back that did not go on yet is replaced, and also that the task was
    /// resumed.
    pub async fn begin_return(&self, new: &TaskReturn, words: Option<&str>) -> StoreResult<()> {
        let project = self.get_task(&new.task_id).await?.project_id;
        let mut tx = self.begin_write().await?;
        let how = new.how.as_str();
        sqlx::query!(
            "INSERT OR REPLACE INTO task_returns
                (task_id, checkpoint_id, how, known_sha, from_sha, created_at, put_back)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            new.task_id,
            new.checkpoint_id,
            how,
            new.known_sha,
            new.from_sha,
            new.created_at,
            new.put_back
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!("DELETE FROM task_resumes WHERE task_id = ?", new.task_id)
            .execute(&mut *tx)
            .await?;
        // What it told other projects after that is not true any more.
        take_back_after(&mut tx, &new.task_id, &new.checkpoint_id).await?;
        if let Some(words) = words {
            let now = now_ms();
            sqlx::query!(
                "UPDATE tasks SET description = ?, updated_at = ? WHERE id = ?",
                words,
                now,
                new.task_id
            )
            .execute(&mut *tx)
            .await?;
            let fields = json!({ "fields": { "description": words } });
            let kind = event_kinds::TASK_EDITED;
            let event = NewEvent::new(kind, Some(&project), Some(&new.task_id), fields);
            insert_event(&mut tx, &event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Notes that the files are back.
    pub async fn files_are_back(&self, task_id: &str) -> StoreResult<()> {
        sqlx::query!(
            "UPDATE task_returns SET put_back = 1 WHERE task_id = ?",
            task_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The way back that a task did not go on from yet.
    pub async fn get_return(&self, task_id: &str) -> StoreResult<Option<TaskReturn>> {
        let row = sqlx::query!(
            r#"SELECT checkpoint_id, how, known_sha, from_sha, created_at, put_back AS "put_back: bool"
               FROM task_returns WHERE task_id = ?"#,
            task_id
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(TaskReturn {
                task_id: task_id.to_owned(),
                checkpoint_id: r.checkpoint_id,
                how: parse(&r.how)?,
                known_sha: r.known_sha,
                from_sha: r.from_sha,
                created_at: r.created_at,
                put_back: r.put_back,
            })
        })
        .transpose()
    }

    /// Forgets the session of a run that never began, with its checkpoints. The name that Claude Code
    /// gives then is the name of nothing.
    pub async fn forget_run_session(&self, run_id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!("UPDATE runs SET session_id = NULL WHERE id = ?", run_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM checkpoints WHERE run_id = ?", run_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkpoints::tests::seed;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn a_way_back_is_known_until_the_task_goes_on() {
        let (store, _dir) = temp_store().await;
        let new = seed(&store).await;
        let one = store.add_checkpoint(&new).await.unwrap();
        let two = store.add_checkpoint(&new).await.unwrap();
        let id = one.task_id.as_str();
        assert_eq!(store.get_return(id).await.unwrap(), None);
        let first = TaskReturn {
            task_id: id.to_owned(),
            checkpoint_id: one.id,
            how: GoBack::Fork,
            known_sha: "known".into(),
            from_sha: "from".into(),
            created_at: 5,
            put_back: false,
        };
        let resumed = crate::TaskResume {
            task_id: id.to_owned(),
            session_id: Some("s".into()),
        };
        store.note_resume(&resumed).await.unwrap();
        store
            .begin_return(&first, Some("Use cents."))
            .await
            .unwrap();
        assert_eq!(store.get_return(id).await.unwrap(), Some(first.clone()));
        assert_eq!(store.get_resume(id).await.unwrap(), None, "replaced");
        assert_eq!(store.get_task(id).await.unwrap().description, "Use cents.");
        let events = store.list_task_events(id).await.unwrap();
        assert_eq!(
            events.last().unwrap().payload["fields"]["description"],
            "Use cents."
        );
        store.files_are_back(id).await.unwrap();
        assert!(store.get_return(id).await.unwrap().unwrap().put_back);

        let second = TaskReturn {
            checkpoint_id: two.id,
            how: GoBack::Files,
            known_sha: "newer".into(),
            ..first
        };
        store.begin_return(&second, None).await.unwrap();
        assert_eq!(store.get_return(id).await.unwrap(), Some(second));
        assert_eq!(store.get_task(id).await.unwrap().description, "Use cents.");
        // It goes with its checkpoint, and when it is forgotten.
        store.forget_checkpoints(id).await.unwrap();
        assert_eq!(store.get_return(id).await.unwrap(), None);
        store.forget_going_on(id).await.unwrap();
    }

    #[tokio::test]
    async fn a_session_that_never_began_leaves_nothing() {
        let (store, _dir) = temp_store().await;
        let new = seed(&store).await;
        store.add_checkpoint(&new).await.unwrap();
        store.set_run_session(&new.run_id, "useless").await.unwrap();
        store.forget_run_session(&new.run_id).await.unwrap();
        assert_eq!(store.get_run(&new.run_id).await.unwrap().session_id, None);
        assert!(store
            .list_checkpoints(&new.task_id)
            .await
            .unwrap()
            .is_empty());
    }
}
