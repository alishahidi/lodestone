//! Permissions that sessions ask the user for: may this command run?

use lodestone_domain::{Answer, Permission};
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Input for a new question.
#[derive(Debug, Clone)]
pub struct NewPermission {
    /// The run whose session asks.
    pub run_id: String,
    /// The tool it wants to use.
    pub tool: String,
    /// The command, or the file.
    pub what: String,
    /// Why nobody but the user can know.
    pub why: String,
    /// How long it waits for an answer, in milliseconds.
    pub wait_ms: i64,
}

impl Store {
    /// Asks the user something. Returns the id of the question.
    pub async fn ask_permission(&self, new: &NewPermission) -> StoreResult<String> {
        let id = new_id();
        let now = now_ms();
        let until = now + new.wait_ms;
        sqlx::query!(
            "INSERT INTO permissions (id, run_id, tool, what, why, asked_at, until)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            id,
            new.run_id,
            new.tool,
            new.what,
            new.why,
            now,
            until
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// The questions that wait for an answer now, the oldest first.
    pub async fn open_permissions(&self) -> StoreResult<Vec<Permission>> {
        let now = now_ms();
        let rows = sqlx::query_as!(
            Permission,
            r#"SELECT q.id, q.run_id, q.tool, q.what, q.why, q.asked_at, q.until,
                t.id AS task_id, k.task_key AS "task_key!: String", p.id AS project_id, p.name AS project, p.workspace_id
               FROM permissions q
               JOIN runs r ON r.id = q.run_id
               JOIN tasks t ON t.id = r.task_id
               JOIN task_keys k ON k.task_id = t.id
               JOIN projects p ON p.id = r.project_id
               WHERE q.answer IS NULL AND q.until > ? AND r.exit_status = 'running'
               ORDER BY q.asked_at, q.id"#,
            now
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// The answer to a question, when there is one.
    pub async fn permission_answer(&self, id: &str) -> StoreResult<Option<Answer>> {
        let row = sqlx::query!("SELECT answer FROM permissions WHERE id = ?", id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| StoreError::not_found("permission", id))?;
        row.answer.as_deref().map(parse).transpose()
    }

    /// Answers a question that is still open, and keeps the answer in the activity, unless it was taken
    /// back. The first answer
    /// counts: it is an error when the question does not wait any more.
    pub async fn answer_permission(&self, id: &str, answer: Answer) -> StoreResult<()> {
        let now = now_ms();
        let text = answer.as_str();
        // Its end is noted a moment after it.
        let after = if answer == Answer::Expired { 0 } else { now };
        let mut tx = self.begin_write().await?;
        let changed = sqlx::query!(
            "UPDATE permissions SET answer = ?, answered_at = ?
             WHERE id = ? AND answer IS NULL AND until > ?
                AND run_id IN (SELECT id FROM runs WHERE exit_status = 'running')",
            text,
            now,
            id,
            after
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if changed == 0 {
            let why = "This question does not wait for an answer any more.";
            return Err(StoreError::Invalid(why.into()));
        }
        if answer == Answer::Withdrawn {
            tx.commit().await?;
            return Ok(());
        }
        let row = sqlx::query!(
            "SELECT q.what, r.project_id, r.task_id FROM permissions q
             JOIN runs r ON r.id = q.run_id WHERE q.id = ?",
            id
        )
        .fetch_one(&mut *tx)
        .await?;
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::PERMISSION_ANSWERED,
                Some(&row.project_id),
                row.task_id.as_deref(),
                json!({ "what": row.what, "answer": answer }),
            ),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::{NewRun, NewTask};
    use lodestone_domain::{RunExitStatus, RunKind};

    #[tokio::test]
    async fn a_question_waits_for_one_answer_as_long_as_its_run_goes_on() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let new = NewTask {
            project_id: project.id.clone(),
            title: "Add a rate".into(),
            ..Default::default()
        };
        let task = store.create_task(&new).await.unwrap();
        let new = NewRun {
            project_id: project.id.clone(),
            task_id: Some(task.id.clone()),
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = store.create_run(&new).await.unwrap();
        let ask = |wait_ms| NewPermission {
            run_id: run.id.clone(),
            tool: "Bash".into(),
            what: "docker ps".into(),
            why: "It would work outside this folder.".into(),
            wait_ms,
        };
        let id = store.ask_permission(&ask(60_000)).await.unwrap();
        let open = store.open_permissions().await.unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!((&open[0].id, &open[0].task_key), (&id, &task.key));
        assert_eq!(store.permission_answer(&id).await.unwrap(), None);

        store.answer_permission(&id, Answer::Allowed).await.unwrap();
        assert!(store.answer_permission(&id, Answer::Denied).await.is_err());
        let answer = store.permission_answer(&id).await.unwrap();
        assert_eq!(answer, Some(Answer::Allowed));
        assert!(store.open_permissions().await.unwrap().is_empty());
        let events = store.list_task_events(&task.id).await.unwrap();
        assert_eq!(events.last().unwrap().payload["answer"], "allowed");

        // One that nobody answered in time.
        let late = store.ask_permission(&ask(0)).await.unwrap();
        assert!(store.open_permissions().await.unwrap().is_empty());
        assert!(store
            .answer_permission(&late, Answer::Allowed)
            .await
            .is_err());
        store
            .answer_permission(&late, Answer::Expired)
            .await
            .unwrap();

        // One whose session is gone.
        let gone = store.ask_permission(&ask(60_000)).await.unwrap();
        let ended = RunExitStatus::Cancelled;
        store.finish_run(&run.id, ended, None).await.unwrap();
        assert!(store.open_permissions().await.unwrap().is_empty());
        assert!(store
            .answer_permission(&gone, Answer::Allowed)
            .await
            .is_err());
    }
}
