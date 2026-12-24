//! The sessions that work in the folders of tasks, and who holds each: Lodestone, the user, or nobody.

use lodestone_domain::{
    EventSource, Id, ProjectStatus, SessionHolder, SessionState, Task, TaskStatus, ToolSession,
};
use serde_json::json;

use crate::events::insert_event;
use crate::rows::parse;
use crate::tasks::move_status;
use crate::{event_kinds, new_id, now_ms, NewEvent, Store, StoreError, StoreResult};

/// What stands for the model of a run that the user made by hand.
pub const BY_HAND: &str = "by hand";

struct SessionRow {
    id: String,
    task_id: String,
    tool: String,
    tool_session: Option<String>,
    folder: String,
    state: String,
    holder: String,
    run_id: Option<String>,
    pid: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<SessionRow> for ToolSession {
    type Error = StoreError;

    fn try_from(r: SessionRow) -> StoreResult<Self> {
        Ok(Self {
            state: parse(&r.state)?,
            holder: parse(&r.holder)?,
            id: r.id,
            task_id: r.task_id,
            tool: r.tool,
            tool_session: r.tool_session,
            folder: r.folder,
            run_id: r.run_id,
            pid: r.pid,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

/// A session that begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    /// The task it works on.
    pub task_id: Id,
    /// The program, such as `claude_code`.
    pub tool: String,
    /// How the program calls the session, when that is known.
    pub tool_session: Option<String>,
    /// The folder it works in.
    pub folder: String,
}

async fn insert(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    new: &NewSession,
    holder: SessionHolder,
    run_id: Option<&str>,
) -> StoreResult<Id> {
    let (id, now) = (new_id(), now_ms());
    let (state, holder) = (SessionState::Open.as_str(), holder.as_str());
    sqlx::query!(
        "INSERT INTO sessions (id, task_id, tool, tool_session, folder, state, holder, run_id, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        new.task_id,
        new.tool,
        new.tool_session,
        new.folder,
        state,
        holder,
        run_id,
        now,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

impl Store {
    /// A session of Lodestone begins in the folder of a task. Refused while the user holds one there.
    pub async fn begin_session(&self, new: &NewSession) -> StoreResult<Id> {
        let mut tx = self.begin_write().await?;
        let now = now_ms();
        // One that was dropped has not said that it ended.
        sqlx::query!(
            "UPDATE sessions SET holder = 'nobody', state = 'ended', updated_at = ?
             WHERE task_id = ? AND holder = 'lodestone'",
            now,
            new.task_id
        )
        .execute(&mut *tx)
        .await?;
        let held = sqlx::query_scalar!(
            "SELECT COUNT(*) FROM sessions WHERE task_id = ? AND holder <> 'nobody'",
            new.task_id
        )
        .fetch_one(&mut *tx)
        .await?;
        if held > 0 {
            return Err(StoreError::Invalid(
                "You work on this task yourself.".into(),
            ));
        }
        let id = insert(&mut tx, new, SessionHolder::Lodestone, None).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// That session has ended. Its name is known now, when it had begun.
    pub async fn end_session(&self, id: &str, tool_session: Option<&str>) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE sessions SET holder = 'nobody', state = 'ended', tool_session = COALESCE(?, tool_session),
                updated_at = ? WHERE id = ?",
            tool_session,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// No session of Lodestone outlives it. Called when it starts.
    pub async fn let_go_of_sessions(&self) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE sessions SET holder = 'nobody', state = 'ended', updated_at = ? WHERE holder = 'lodestone'",
            now
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The sessions of a task, the newest first.
    pub async fn list_sessions(&self, task_id: &str) -> StoreResult<Vec<ToolSession>> {
        let rows = sqlx::query_as!(
            SessionRow,
            "SELECT id, task_id, tool, tool_session, folder, state, holder, run_id, pid, created_at, updated_at
             FROM sessions WHERE task_id = ? ORDER BY rowid DESC",
            task_id
        );
        let rows = rows.fetch_all(&self.pool).await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    /// The tasks of all projects that the user works on by hand, each with its project.
    pub async fn tasks_with_you(&self) -> StoreResult<Vec<(Id, Id)>> {
        let rows =
            sqlx::query!("SELECT id, project_id FROM tasks WHERE status = 'with_you' ORDER BY id");
        let rows = rows.fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| (r.id, r.project_id)).collect())
    }

    /// Finds a task by its id, or by its key such as `BIL-32`. Several projects can use the same key.
    pub async fn find_tasks(&self, name: &str) -> StoreResult<Vec<Task>> {
        let ids = sqlx::query_scalar!(
            r#"SELECT task_id AS "id!: String" FROM task_keys WHERE task_id = ? OR UPPER(task_key) = UPPER(?)"#,
            name,
            name
        )
        .fetch_all(&self.pool)
        .await?;
        let mut tasks = Vec::with_capacity(ids.len());
        for id in ids {
            tasks.push(self.get_task(&id).await?);
        }
        Ok(tasks)
    }

    /// Gives a task to the user, all at once or not at all: from then on Lodestone starts, checks and deletes nothing
    /// there. A run stands for what they do, so that their work can be checked like any other.
    pub async fn take_by_hand(&self, new: &NewSession) -> StoreResult<ToolSession> {
        let mut tx = self.begin_write().await?;
        let row = sqlx::query!(
            r#"SELECT k.task_key AS "key!: String", t.status, t.project_id, p.status AS project_status
               FROM tasks t JOIN projects p ON p.id = t.project_id JOIN task_keys k ON k.task_id = t.id
               WHERE t.id = ?"#,
            new.task_id
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| StoreError::not_found("task", &new.task_id))?;
        let refuse = |why: String| Err(StoreError::Invalid(format!("{} {why}", row.key)));
        let status: TaskStatus = parse(&row.status)?;
        let project: ProjectStatus = parse(&row.project_status)?;
        if status == TaskStatus::Ready && project == ProjectStatus::Running {
            return refuse("can start at any moment. Pause its project first.".into());
        }
        let can = [
            TaskStatus::Ready,
            TaskStatus::Paused,
            TaskStatus::NeedsHuman,
            TaskStatus::Failed,
        ];
        if !can.contains(&status) {
            return refuse(format!("cannot be opened now: it is {status}."));
        }
        let unfinished = sqlx::query_scalar!(
            "SELECT COUNT(*) FROM task_returns WHERE task_id = ? AND put_back = 0",
            new.task_id
        );
        if unfinished.fetch_one(&mut *tx).await? > 0 {
            return refuse(
                "goes back to a checkpoint, and not all files are back. Go back once more.".into(),
            );
        }
        let (run_id, now) = (new_id(), now_ms());
        // Not `running`: that is for what Lodestone runs. Until it is given back, it is work that waits.
        sqlx::query!(
            "INSERT INTO runs (id, project_id, task_id, kind, model, session_id, started_at, ended_at, exit_status,
                created_at, updated_at)
             VALUES (?, ?, ?, 'execute', ?, ?, ?, ?, 'paused', ?, ?)",
            run_id,
            row.project_id,
            new.task_id,
            BY_HAND,
            new.tool_session,
            now,
            now,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
        let id = insert(&mut tx, new, SessionHolder::User, Some(&run_id)).await?;
        sqlx::query!("DELETE FROM task_returns WHERE task_id = ?", new.task_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM task_resumes WHERE task_id = ?", new.task_id)
            .execute(&mut *tx)
            .await?;
        let why =
            Some("You work on it by hand. Lodestone does nothing here until you give it back.");
        move_status(
            &mut tx,
            &new.task_id,
            |from| from.transition(TaskStatus::WithYou),
            why,
        )
        .await?;
        let event = NewEvent {
            source: EventSource::User,
            ..NewEvent::new(
                event_kinds::TASK_BY_HAND,
                Some(&row.project_id),
                Some(&new.task_id),
                json!({ "action": "opened", "run_id": run_id }),
            )
        };
        insert_event(&mut tx, &event).await?;
        tx.commit().await?;
        let all = self.list_sessions(&new.task_id).await?;
        let own = all.into_iter().find(|s| s.id == id);
        own.ok_or_else(|| StoreError::not_found("session", &id))
    }

    /// Notes which process the session of the user is, and how its program calls it.
    pub async fn note_process(
        &self,
        id: &str,
        pid: Option<u32>,
        tool_session: Option<&str>,
    ) -> StoreResult<()> {
        let (now, pid) = (now_ms(), pid.map(i64::from));
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "UPDATE sessions SET pid = ?, tool_session = COALESCE(?, tool_session), updated_at = ? WHERE id = ?",
            pid,
            tool_session,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE runs SET session_id = COALESCE(?, session_id), updated_at = ?
             WHERE id = (SELECT run_id FROM sessions WHERE id = ?)",
            tool_session,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Takes a task back from the user, for the reason that it stands with then. Its attempts begin anew.
    pub async fn give_back(&self, task_id: &str, summary: &str, reason: &str) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        move_status(&mut tx, task_id, TaskStatus::give_back, Some(reason)).await?;
        let now = now_ms();
        sqlx::query!(
            "UPDATE runs SET exit_status = 'success', ended_at = ?, updated_at = ?
             WHERE id = (SELECT run_id FROM sessions WHERE task_id = ? AND holder = 'user')",
            now,
            now,
            task_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE sessions SET holder = 'nobody', state = 'ended', pid = NULL, updated_at = ?
             WHERE task_id = ? AND holder = 'user'",
            now,
            task_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE tasks SET attempts = 0, summary = ?, commit_sha = NULL WHERE id = ?",
            summary,
            task_id
        )
        .execute(&mut *tx)
        .await?;
        let event = NewEvent {
            source: EventSource::User,
            ..NewEvent::new(
                event_kinds::TASK_BY_HAND,
                None,
                Some(task_id),
                json!({ "action": "given_back" }),
            )
        };
        let project = sqlx::query_scalar!("SELECT project_id FROM tasks WHERE id = ?", task_id);
        let event = NewEvent {
            project_id: Some(project.fetch_one(&mut *tx).await?),
            ..event
        };
        insert_event(&mut tx, &event).await?;
        tx.commit().await?;
        self.get_task(task_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkpoints::tests::seed;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn two_never_hold_the_folder_of_a_task() {
        let (store, _dir) = temp_store().await;
        let id = seed(&store).await.task_id;
        let new = NewSession {
            task_id: id.clone(),
            tool: "claude_code".into(),
            tool_session: None,
            folder: "/data/T".into(),
        };
        // It waits for nothing, but was not looked at yet.
        assert!(store.take_by_hand(&new).await.is_err());
        store
            .set_task_status(&id, TaskStatus::Ready, None)
            .await
            .unwrap();

        let ours = store.begin_session(&new).await.unwrap();
        assert!(
            store.take_by_hand(&new).await.is_err(),
            "Lodestone holds it"
        );
        assert_eq!(store.get_task(&id).await.unwrap().status, TaskStatus::Ready);
        store.end_session(&ours, Some("s1")).await.unwrap();

        let yours = store.take_by_hand(&new).await.unwrap();
        assert_eq!(
            (yours.holder, yours.state),
            (SessionHolder::User, SessionState::Open)
        );
        assert!(
            store.begin_session(&new).await.is_err(),
            "the user holds it"
        );
        assert!(store.take_by_hand(&new).await.is_err(), "once is enough");
        for to in TaskStatus::ALL
            .iter()
            .filter(|s| **s != TaskStatus::WithYou)
        {
            assert!(store.set_task_status(&id, *to, None).await.is_err(), "{to}");
        }
        // It outlives Lodestone.
        store.let_go_of_sessions().await.unwrap();
        assert_eq!(store.tasks_with_you().await.unwrap().len(), 1);

        let back = store
            .give_back(&id, "By hand.", "Look at it.")
            .await
            .unwrap();
        assert_eq!((back.status, back.attempts), (TaskStatus::Ready, 0));
        let all = store.list_sessions(&id).await.unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|s| s.holder == SessionHolder::Nobody));
        assert!(store.give_back(&id, "", "").await.is_err());
        assert!(store.begin_session(&new).await.is_ok());
    }
}
