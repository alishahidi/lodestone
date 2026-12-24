//! What the user says to the sessions that work on a task.

use lodestone_domain::TaskMessage;
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

impl Store {
    /// Keeps something the user says to the session of a task. It is refused when no session works on the
    /// task or can go on with it.
    pub async fn add_message(&self, task_id: &str, text: &str) -> StoreResult<TaskMessage> {
        self.keep_message(task_id, text, None).await
    }

    /// See [`Store::add_message`], for words that pass on this message of another project. A task gets it only once.
    pub async fn add_passed_on(
        &self,
        task_id: &str,
        text: &str,
        message_id: &str,
    ) -> StoreResult<TaskMessage> {
        self.keep_message(task_id, text, Some(message_id)).await
    }

    async fn keep_message(
        &self,
        task_id: &str,
        text: &str,
        passes_on: Option<&str>,
    ) -> StoreResult<TaskMessage> {
        let task = self.get_task(task_id).await?;
        let (id, now) = (new_id(), now_ms());
        let mut tx = self.begin_write().await?;
        let known = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM task_messages WHERE task_id = ?1 AND passes_on = ?2)
                OR EXISTS (SELECT 1 FROM project_message_readers WHERE task_id = ?1 AND message_id = ?2) AS "known!: bool""#,
            task_id,
            passes_on
        );
        if known.fetch_one(&mut *tx).await? {
            let why = format!("{} was told this already.", task.key);
            return Err(StoreError::Invalid(why));
        }
        let added = sqlx::query!(
            "INSERT INTO task_messages (id, task_id, text, sent_at, passes_on)
             SELECT ?, id, ?, ?, ? FROM tasks WHERE id = ? AND status IN ('in_progress', 'paused')",
            id,
            text,
            now,
            passes_on,
            task_id
        )
        .execute(&mut *tx)
        .await?;
        if added.rows_affected() == 0 {
            let why = format!(
                "No session works on {} now, so nobody would read it.",
                task.key
            );
            return Err(StoreError::Invalid(why));
        }
        let payload = json!({ "text": text });
        let (project, task) = (Some(task.project_id.as_str()), Some(task_id));
        let event = NewEvent::new(event_kinds::MESSAGE_SENT, project, task, payload);
        insert_event(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(TaskMessage {
            id,
            task_id: task_id.to_owned(),
            text: text.to_owned(),
            sent_at: now,
            heard_at: None,
        })
    }

    /// Keeps something for the next session of a task that is ready to go on.
    pub async fn add_message_for_later(&self, task_id: &str, text: &str) -> StoreResult<()> {
        let project = self.get_task(task_id).await?.project_id;
        let (id, now) = (new_id(), now_ms());
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "INSERT INTO task_messages (id, task_id, text, sent_at) VALUES (?, ?, ?, ?)",
            id,
            task_id,
            text,
            now
        )
        .execute(&mut *tx)
        .await?;
        let payload = json!({ "text": text });
        let kind = event_kinds::MESSAGE_SENT;
        let event = NewEvent::new(kind, Some(&project), Some(task_id), payload);
        insert_event(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Everything the user said to the sessions of a task, the oldest first.
    pub async fn list_messages(&self, task_id: &str) -> StoreResult<Vec<TaskMessage>> {
        let rows = sqlx::query_as!(
            TaskMessage,
            "SELECT id, task_id, text, sent_at, heard_at FROM task_messages
             WHERE task_id = ? ORDER BY sent_at, rowid",
            task_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Notes that a session has read a message. The first time counts. When it passes on what another project told, the
    /// task was told that now.
    pub async fn message_heard(&self, id: &str) -> StoreResult<()> {
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "UPDATE task_messages SET heard_at = ? WHERE id = ? AND heard_at IS NULL",
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT OR IGNORE INTO project_message_readers (message_id, task_id, told_at)
             SELECT passes_on, task_id, ? FROM task_messages WHERE id = ? AND passes_on IS NOT NULL",
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Forgets what was said to the sessions of a task. The activity still has it.
    pub async fn forget_messages(&self, task_id: &str) -> StoreResult<()> {
        sqlx::query!("DELETE FROM task_messages WHERE task_id = ?", task_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::NewTask;
    use lodestone_domain::TaskStatus;

    #[tokio::test]
    async fn a_message_is_kept_until_a_session_has_read_it() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let new = NewTask {
            project_id: project.id.clone(),
            title: "Add a rate".into(),
            ..Default::default()
        };
        let task = store.create_task(&new).await.unwrap();
        let refused = store.add_message(&task.id, "Hello").await.unwrap_err();
        assert!(refused.to_string().contains(&task.key), "{refused}");
        assert!(store.list_messages(&task.id).await.unwrap().is_empty());

        for to in [TaskStatus::Ready, TaskStatus::InProgress] {
            store.set_task_status(&task.id, to, None).await.unwrap();
        }
        let one = store
            .add_message(&task.id, "Also the README")
            .await
            .unwrap();
        let two = store.add_message(&task.id, "And the notes").await.unwrap();
        store.message_heard(&one.id).await.unwrap();
        let first = store.list_messages(&task.id).await.unwrap();
        assert_eq!((&first[0].id, &first[1].id), (&one.id, &two.id));
        assert!(first[0].heard_at.is_some() && first[1].heard_at.is_none());
        store.message_heard(&one.id).await.unwrap();
        assert_eq!(store.list_messages(&task.id).await.unwrap(), first);
        let events = store.list_task_events(&task.id).await.unwrap();
        assert_eq!(events.last().unwrap().payload["text"], "And the notes");

        // Nobody reads one that comes while the work is checked, so all must be read before.
        let status = || async { store.get_task(&task.id).await.unwrap().status };
        assert!(!store.begin_check(&task.id).await.unwrap());
        assert_eq!(status().await, TaskStatus::InProgress);
        store.message_heard(&two.id).await.unwrap();
        assert!(store.begin_check(&task.id).await.unwrap());
        assert_eq!(status().await, TaskStatus::Verifying);
        assert!(store.add_message(&task.id, "Too late").await.is_err());

        store.forget_messages(&task.id).await.unwrap();
        assert!(store.list_messages(&task.id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn messages_of_the_same_moment_stay_in_order() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let new = NewTask {
            project_id: project.id.clone(),
            title: "Add a rate".into(),
            ..Default::default()
        };
        let task = store.create_task(&new).await.unwrap();
        let said: Vec<String> = (1..=12).map(|n| format!("Message {n}")).collect();
        for text in &said {
            store.add_message_for_later(&task.id, text).await.unwrap();
        }
        let moment = sqlx::query("UPDATE task_messages SET sent_at = 1");
        moment.execute(&store.pool).await.unwrap();
        let kept = store.list_messages(&task.id).await.unwrap();
        let kept: Vec<String> = kept.into_iter().map(|m| m.text).collect();
        assert_eq!(kept, said);
    }
}
