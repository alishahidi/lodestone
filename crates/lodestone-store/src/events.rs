//! Append-only activity log.

use std::collections::HashMap;

use lodestone_domain::{Event, EventSource};
use sqlx::SqliteConnection;

use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, Store, StoreResult};

/// Well-known event kinds. Other kinds are allowed; these are the ones the
/// app writes itself.
pub mod event_kinds {
    /// A workspace was created or deleted. Payload: `{workspace_id, action, name?}`.
    pub const WORKSPACE_CHANGED: &str = "workspace.changed";
    /// A project was created or deleted. Payload: `{action, name, project_id?}`.
    pub const PROJECT_CHANGED: &str = "project.changed";
    /// A project's status changed. Payload: `{from, to, reason?}`.
    pub const PROJECT_STATUS: &str = "project.status_changed";
    /// A task's status changed. Payload: `{from, to, reason?}`.
    pub const TASK_STATUS: &str = "task.status_changed";
    /// A task's fields were edited.
    pub const TASK_EDITED: &str = "task.edited";
    /// A run started. Payload: `{run_id, kind, model}`.
    pub const RUN_STARTED: &str = "run.started";
    /// A run ended. Payload: `{run_id, exit_status, error?}`.
    pub const RUN_ENDED: &str = "run.ended";
    /// A document was saved. Payload: `{document_id, version}`.
    pub const DOCUMENT_SAVED: &str = "document.saved";
    /// A plan was approved. Payload: `{milestones, tasks}`, how many of each.
    pub const PLAN_APPROVED: &str = "plan.approved";
    /// A decision was recorded.
    pub const DECISION_LOGGED: &str = "decision.logged";
    /// An item of the library was created, changed or deleted. Payload: `{item_id, action, kind, name}`.
    pub const LIBRARY_CHANGED: &str = "library.changed";
    /// The library was written into the project, or that was undone. Payload: `{action, files}`.
    pub const LIBRARY_APPLIED: &str = "library.applied";
    /// A budget crossed a threshold.
    pub const BUDGET_THRESHOLD: &str = "budget.threshold";
    /// The user answered a question of a session, or did not. Payload: `{what, answer}`.
    pub const PERMISSION_ANSWERED: &str = "permission.answered";
    /// A session says that its task cannot be done. Payload: `{run_id, what}`.
    pub const BLOCKER_REPORTED: &str = "blocker.reported";
    /// A session did not work on its task any more: it was told so, or stopped. Payload: `{why, stopped}`.
    pub const RUN_DRIFTED: &str = "run.drifted";
    /// A session was stopped because the same error came back. Payload:
    /// `{run_id, error, count, checkpoint_id, steps}`.
    pub const RUN_CIRCLES: &str = "run.circles";
    /// The user took a task to work on it by hand, or gave it back. Payload: `{action, run_id?}`.
    pub const TASK_BY_HAND: &str = "task.by_hand";
    /// The user said something to a session. Payload: `{text}`.
    pub const MESSAGE_SENT: &str = "message.sent";
    /// A session left a note. Payload: `{run_id, text}`.
    pub const NOTE_ADDED: &str = "note.added";
    /// A task told another project something. Payload: `{to, text}`, with the name of that project.
    pub const PROJECT_TOLD: &str = "project_message.sent";
    /// A task of another project told this one something. Payload: `{from, task, text}`, with the name of that
    /// project and the key of its task.
    pub const PROJECT_HEARD: &str = "project_message.received";
}

/// Input for a new event.
#[derive(Debug, Clone, Default)]
pub struct NewEvent {
    /// Project, if any.
    pub project_id: Option<String>,
    /// Task, if any.
    pub task_id: Option<String>,
    /// Kind (see [`event_kinds`]).
    pub kind: String,
    /// Who it is from.
    pub source: EventSource,
    /// Kind-specific data.
    pub payload: serde_json::Value,
}

impl NewEvent {
    /// Builds an event for a project (and optionally a task).
    pub fn new(
        kind: &str,
        project_id: Option<&str>,
        task_id: Option<&str>,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            project_id: project_id.map(str::to_owned),
            task_id: task_id.map(str::to_owned),
            kind: kind.to_owned(),
            source: EventSource::default(),
            payload,
        }
    }
}

struct EventRow {
    id: String,
    project_id: Option<String>,
    task_id: Option<String>,
    task_key: Option<String>,
    kind: String,
    source: String,
    payload: String,
    created_at: i64,
}

impl TryFrom<EventRow> for Event {
    type Error = crate::StoreError;

    fn try_from(r: EventRow) -> StoreResult<Self> {
        Ok(Event {
            id: r.id,
            project_id: r.project_id,
            task_id: r.task_id,
            task_key: r.task_key,
            kind: r.kind,
            source: parse(&r.source)?,
            payload: from_json("events.payload", &r.payload)?,
            created_at: r.created_at,
            updated_at: r.created_at,
        })
    }
}

/// Inserts an event on an existing connection or transaction.
pub(crate) async fn insert_event(conn: &mut SqliteConnection, ev: &NewEvent) -> StoreResult<()> {
    let id = new_id();
    let now = now_ms();
    let payload = to_json("events.payload", &ev.payload)?;
    let source = ev.source.as_str();
    sqlx::query!(
        "INSERT INTO events (id, project_id, task_id, kind, source, payload, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        ev.project_id,
        ev.task_id,
        ev.kind,
        source,
        payload,
        now,
        now
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

impl Store {
    /// When each task of a project was last done, for those where that was from `from` until just before `until`.
    pub async fn tasks_done_between(
        &self,
        project_id: &str,
        from: i64,
        until: i64,
    ) -> StoreResult<HashMap<String, i64>> {
        let rows = sqlx::query!(
            r#"SELECT task_id AS "task_id!: String", MAX(created_at) AS "at!: i64" FROM events
               WHERE project_id = ? AND kind = ? AND task_id IS NOT NULL AND json_extract(payload, '$.to') = 'done'
               GROUP BY task_id HAVING MAX(created_at) >= ? AND MAX(created_at) < ?"#,
            project_id,
            event_kinds::TASK_STATUS,
            from,
            until
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.task_id, r.at)).collect())
    }

    /// Appends an event.
    pub async fn append_event(&self, ev: &NewEvent) -> StoreResult<()> {
        let mut conn = self.pool.acquire().await?;
        insert_event(&mut conn, ev).await
    }

    /// Latest events for a project, newest first.
    pub async fn list_project_events(
        &self,
        project_id: &str,
        limit: i64,
    ) -> StoreResult<Vec<Event>> {
        let rows = sqlx::query_as!(
            EventRow,
            r#"SELECT e.id, e.project_id, e.task_id, k.task_key AS "task_key?: String", e.kind,
                e.source, e.payload, e.created_at
               FROM events e LEFT JOIN task_keys k ON k.task_id = e.task_id
               WHERE e.project_id = ? ORDER BY e.created_at DESC, e.id DESC LIMIT ?"#,
            project_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Event::try_from).collect()
    }

    /// Latest events across all projects, newest first.
    pub async fn list_recent_events(&self, limit: i64) -> StoreResult<Vec<Event>> {
        let rows = sqlx::query_as!(
            EventRow,
            r#"SELECT e.id, e.project_id, e.task_id, k.task_key AS "task_key?: String", e.kind,
                e.source, e.payload, e.created_at
               FROM events e LEFT JOIN task_keys k ON k.task_id = e.task_id
               ORDER BY e.created_at DESC, e.id DESC LIMIT ?"#,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Event::try_from).collect()
    }

    /// Events for one task, oldest first.
    pub async fn list_task_events(&self, task_id: &str) -> StoreResult<Vec<Event>> {
        let rows = sqlx::query_as!(
            EventRow,
            r#"SELECT e.id, e.project_id, e.task_id, k.task_key AS "task_key?: String", e.kind,
                e.source, e.payload, e.created_at
               FROM events e LEFT JOIN task_keys k ON k.task_id = e.task_id
               WHERE e.task_id = ? ORDER BY e.created_at ASC, e.id ASC"#,
            task_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Event::try_from).collect()
    }
}
