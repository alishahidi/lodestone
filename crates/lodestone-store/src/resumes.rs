//! Tasks that were resumed and whose work did not go on yet.

use lodestone_domain::Id;

use crate::{Store, StoreResult};

/// How a resumed task goes on in its folder. It ends when a session has begun there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskResume {
    /// The task.
    pub task_id: Id,
    /// The session of Claude Code that was paused. Without it a new one does the next attempt.
    pub session_id: Option<String>,
}

impl Store {
    /// Notes that a task goes on in its folder. When that is noted already, only a session changes it.
    pub async fn note_resume(&self, new: &TaskResume) -> StoreResult<()> {
        sqlx::query!(
            "INSERT INTO task_resumes (task_id, session_id) VALUES (?, ?)
             ON CONFLICT (task_id)
             DO UPDATE SET session_id = COALESCE(excluded.session_id, session_id)",
            new.task_id,
            new.session_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// How a task goes on that was resumed, until it did.
    pub async fn get_resume(&self, task_id: &str) -> StoreResult<Option<TaskResume>> {
        let row = sqlx::query_as!(
            TaskResume,
            "SELECT task_id, session_id FROM task_resumes WHERE task_id = ?",
            task_id
        );
        Ok(row.fetch_optional(&self.pool).await?)
    }

    /// True while a task is to go on in its folder, where it was paused or went back to, and no session
    /// has begun there yet.
    pub async fn is_to_go_on(&self, task_id: &str) -> StoreResult<bool> {
        let resumed = self.get_resume(task_id).await?.is_some();
        Ok(resumed || self.get_return(task_id).await?.is_some())
    }

    /// Forgets how a task was to go on: it did, or will not.
    pub async fn forget_going_on(&self, task_id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!("DELETE FROM task_resumes WHERE task_id = ?", task_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM task_returns WHERE task_id = ?", task_id)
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
    async fn a_resumed_task_is_known_until_it_goes_on() {
        let (store, _dir) = temp_store().await;
        let id = seed(&store).await.task_id;
        assert!(!store.is_to_go_on(&id).await.unwrap());
        let new = |session: Option<&str>| TaskResume {
            task_id: id.clone(),
            session_id: session.map(Into::into),
        };
        for (noted, kept) in [
            (None, None),
            (Some("s"), Some("s")),
            (None, Some("s")),
            (Some("t"), Some("t")),
        ] {
            store.note_resume(&new(noted)).await.unwrap();
            assert_eq!(store.get_resume(&id).await.unwrap(), Some(new(kept)));
        }
        assert!(store.is_to_go_on(&id).await.unwrap());
        store.forget_going_on(&id).await.unwrap();
        assert_eq!(store.get_resume(&id).await.unwrap(), None);
    }
}
