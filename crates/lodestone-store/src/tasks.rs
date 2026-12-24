//! Task repository, including dependencies and status transitions.

use std::collections::{HashMap, HashSet};

use lodestone_domain::{LinkedTask, Task, TaskSize, TaskStatus, TaskWay, TransitionError};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Input for a new task.
#[derive(Debug, Clone, Default)]
pub struct NewTask {
    /// Id to use; generated when `None`. Lets the planner wire dependencies
    /// before inserting.
    pub id: Option<String>,
    /// Owning project.
    pub project_id: String,
    /// Owning milestone.
    pub milestone_id: Option<String>,
    /// Title.
    pub title: String,
    /// Description.
    pub description: String,
    /// Tags.
    pub tags: Vec<String>,
    /// Size (defaults to `s`).
    pub size: Option<TaskSize>,
    /// How much is done around the work.
    pub way: TaskWay,
    /// Editable globs.
    pub scope_paths: Vec<String>,
    /// Files to read.
    pub context_files: Vec<String>,
    /// Acceptance criteria.
    pub acceptance_criteria: Vec<String>,
    /// Dependency ids.
    pub depends_on: Vec<String>,
    /// Model override.
    pub model: Option<String>,
    /// Token estimate.
    pub token_estimate: i64,
    /// Order within the milestone.
    pub order: i64,
}

/// Editable task fields. `None` leaves a field unchanged.
#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct TaskPatch {
    /// New title.
    pub title: Option<String>,
    /// New description.
    pub description: Option<String>,
    /// New milestone (`Some(None)` clears it).
    pub milestone_id: Option<Option<String>>,
    /// New tags.
    pub tags: Option<Vec<String>>,
    /// New size.
    pub size: Option<TaskSize>,
    /// New scope globs.
    pub scope_paths: Option<Vec<String>>,
    /// New context files.
    pub context_files: Option<Vec<String>>,
    /// New acceptance criteria.
    pub acceptance_criteria: Option<Vec<String>>,
    /// New dependencies.
    pub depends_on: Option<Vec<String>>,
    /// New model override (`Some(None)` clears it).
    pub model: Option<Option<String>>,
    /// New estimate.
    pub token_estimate: Option<i64>,
    /// New order.
    pub order: Option<i64>,
}

struct TaskRow {
    id: String,
    key: String,
    project_id: String,
    milestone_id: Option<String>,
    title: String,
    description: String,
    tags: String,
    size: String,
    way: String,
    scope_paths: String,
    context_files: String,
    acceptance_criteria: String,
    model: Option<String>,
    token_estimate: i64,
    status: String,
    attempts: i64,
    summary: Option<String>,
    order: i64,
    commit_sha: Option<String>,
    status_reason: Option<String>,
    feedback: Option<String>,
    created_at: i64,
    updated_at: i64,
}

impl TaskRow {
    fn into_task(self, depends_on: Vec<String>) -> StoreResult<Task> {
        Ok(Task {
            id: self.id,
            key: self.key,
            project_id: self.project_id,
            milestone_id: self.milestone_id,
            title: self.title,
            description: self.description,
            tags: from_json("tasks.tags", &self.tags)?,
            size: parse(&self.size)?,
            way: parse(&self.way)?,
            scope_paths: from_json("tasks.scope_paths", &self.scope_paths)?,
            context_files: from_json("tasks.context_files", &self.context_files)?,
            acceptance_criteria: from_json("tasks.acceptance_criteria", &self.acceptance_criteria)?,
            depends_on,
            model: self.model,
            token_estimate: self.token_estimate,
            status: parse(&self.status)?,
            attempts: self.attempts,
            summary: self.summary,
            order: self.order,
            commit_sha: self.commit_sha,
            status_reason: self.status_reason,
            feedback: self.feedback,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

pub(crate) async fn replace_dependencies(
    conn: &mut SqliteConnection,
    task_id: &str,
    deps: &[String],
) -> StoreResult<()> {
    sqlx::query!("DELETE FROM task_dependencies WHERE task_id = ?", task_id)
        .execute(&mut *conn)
        .await?;
    for dep in deps {
        if dep == task_id {
            return Err(StoreError::Invalid(
                "A task cannot depend on itself.".into(),
            ));
        }
        sqlx::query!(
            "INSERT OR IGNORE INTO task_dependencies (task_id, depends_on_id) VALUES (?, ?)",
            task_id,
            dep
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Refuses a task that would wait for itself through others, also in other projects, and one that waits for a task that is
/// not there.
async fn refuse_circle(conn: &mut SqliteConnection, task_id: &str) -> StoreResult<()> {
    let is_circle = sqlx::query_scalar!(
        r#"WITH RECURSIVE needed(id) AS (
               SELECT depends_on_id FROM task_dependencies WHERE task_id = ?1
               UNION
               SELECT d.depends_on_id FROM task_dependencies d JOIN needed n ON d.task_id = n.id)
           SELECT EXISTS (SELECT 1 FROM needed WHERE id = ?1) AS "found!: bool""#,
        task_id
    )
    .fetch_one(&mut *conn)
    .await?;
    if is_circle {
        let why =
            "These tasks would wait for each other. Take one of them away from \"Waits for\".";
        return Err(StoreError::Invalid(why.into()));
    }
    Ok(())
}

/// Takes the project's next task number. It is never given out again, even if the task is deleted.
async fn take_task_number(conn: &mut SqliteConnection, project_id: &str) -> StoreResult<i64> {
    sqlx::query_scalar!(
        r#"UPDATE projects SET next_task_number = next_task_number + 1 WHERE id = ?
           RETURNING next_task_number - 1 AS "number!: i64""#,
        project_id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| StoreError::not_found("project", project_id))
}

pub(crate) async fn insert_task(conn: &mut SqliteConnection, t: &NewTask) -> StoreResult<String> {
    let id = t.id.clone().unwrap_or_else(new_id);
    let now = now_ms();
    let tags = to_json("tasks.tags", &t.tags)?;
    let scope = to_json("tasks.scope_paths", &t.scope_paths)?;
    let ctx = to_json("tasks.context_files", &t.context_files)?;
    let ac = to_json("tasks.acceptance_criteria", &t.acceptance_criteria)?;
    let size = t.size.unwrap_or(TaskSize::S).as_str();
    let way = t.way.as_str();
    let status = TaskStatus::Todo.as_str();
    let number = take_task_number(conn, &t.project_id).await?;
    sqlx::query!(
        r#"INSERT INTO tasks (id, project_id, number, milestone_id, title, description, tags, size, way, scope_paths,
            context_files, acceptance_criteria, model, token_estimate, status, attempts,
            "order", created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?)"#,
        id,
        t.project_id,
        number,
        t.milestone_id,
        t.title,
        t.description,
        tags,
        size,
        way,
        scope,
        ctx,
        ac,
        t.model,
        t.token_estimate,
        status,
        t.order,
        now,
        now
    )
    .execute(&mut *conn)
    .await?;
    Ok(id)
}

impl Store {
    /// Creates one task (and its dependency links).
    pub async fn create_task(&self, input: &NewTask) -> StoreResult<Task> {
        if input.title.trim().is_empty() {
            return Err(StoreError::Invalid("Task title cannot be empty.".into()));
        }
        let mut tx = self.begin_write().await?;
        let id = insert_task(&mut tx, input).await?;
        replace_dependencies(&mut tx, &id, &input.depends_on).await?;
        tx.commit().await?;
        self.get_task(&id).await
    }

    /// Creates many tasks atomically. Dependencies may point at tasks in the
    /// same batch (give them explicit ids), so links are added after all rows.
    pub async fn create_tasks(&self, inputs: &[NewTask]) -> StoreResult<Vec<String>> {
        let mut tx = self.begin_write().await?;
        let mut ids = Vec::with_capacity(inputs.len());
        for t in inputs {
            ids.push(insert_task(&mut tx, t).await?);
        }
        for (t, id) in inputs.iter().zip(&ids) {
            replace_dependencies(&mut tx, id, &t.depends_on).await?;
        }
        tx.commit().await?;
        Ok(ids)
    }

    /// Loads one task.
    pub async fn get_task(&self, id: &str) -> StoreResult<Task> {
        let row = sqlx::query_as!(
            TaskRow,
            r#"SELECT t.id, k.task_key AS "key!: String", t.project_id, t.milestone_id, t.title,
                t.description, t.tags, t.size, t.way, t.scope_paths, t.context_files,
                t.acceptance_criteria, t.model, t.token_estimate, t.status,
                t.attempts, t.summary, t."order", t.commit_sha, t.status_reason, t.feedback,
                t.created_at, t.updated_at
               FROM tasks t JOIN task_keys k ON k.task_id = t.id WHERE t.id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("task", id))?;
        let deps = sqlx::query_scalar!(
            "SELECT depends_on_id FROM task_dependencies WHERE task_id = ? ORDER BY depends_on_id",
            id
        )
        .fetch_all(&self.pool)
        .await?;
        row.into_task(deps)
    }

    /// The tasks of a workspace that are worked on, wait for something, or stopped, by project and then as on its board.
    /// And the newest `commits` tasks that became a commit. All others are left alone, because there can be thousands.
    pub async fn list_tasks_now(&self, workspace_id: &str, commits: i64) -> StoreResult<Vec<Task>> {
        let ids = sqlx::query_scalar!(
            r#"SELECT t.id AS "id!: String" FROM projects p JOIN tasks t ON t.project_id = p.id
               LEFT JOIN milestones m ON m.id = t.milestone_id
               WHERE p.workspace_id = ?1 AND (
                   t.status IN ('in_progress', 'verifying', 'paused', 'with_you', 'needs_human', 'failed',
                       'blocked')
                   OR t.id IN (
                       SELECT d.id FROM projects o JOIN tasks d ON d.project_id = o.id
                       WHERE o.workspace_id = ?1 AND d.status = 'done' AND d.commit_sha IS NOT NULL
                       ORDER BY d.updated_at DESC, d.id LIMIT ?2))
               ORDER BY p.name, p.id, COALESCE(m."order", 9223372036854775807), t."order", t.id"#,
            workspace_id,
            commits
        )
        .fetch_all(&self.pool)
        .await?;
        let mut tasks = Vec::with_capacity(ids.len());
        for id in ids {
            match self.get_task(&id).await {
                Ok(task) => tasks.push(task),
                // It was deleted in this moment.
                Err(StoreError::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(tasks)
    }

    /// The tasks of a workspace whose work ended last, with the time, the newest first and at most `most`. It ended when the
    /// task was over or needed a person; what the person decided after that does not count. A task that was only skipped,
    /// or marked as done, was never worked on.
    pub async fn list_tasks_ended(
        &self,
        workspace_id: &str,
        most: i64,
    ) -> StoreResult<Vec<(Task, i64)>> {
        // The index by time gives the newest first, so this ends after a few. A blocked task was taken up, but its work
        // could not begin.
        let rows = sqlx::query!(
            r#"SELECT t.id AS "id!: String", e.created_at AS "at!: i64"
               FROM events e INDEXED BY idx_events_created
               CROSS JOIN tasks t ON t.id = e.task_id
               CROSS JOIN projects p ON p.id = t.project_id
               WHERE p.workspace_id = ?1 AND e.kind = 'task.status_changed'
                 AND t.status IN ('done', 'skipped', 'failed', 'blocked', 'needs_human')
                 AND json_extract(e.payload, '$.to') IN ('done', 'skipped', 'failed', 'blocked', 'needs_human')
                 AND json_extract(e.payload, '$.from') NOT IN ('done', 'skipped', 'failed', 'blocked', 'needs_human')
                 AND NOT EXISTS (
                     SELECT 1 FROM events l WHERE l.task_id = t.id AND l.kind = e.kind
                       AND (l.created_at, l.rowid) > (e.created_at, e.rowid)
                       AND json_extract(l.payload, '$.to') NOT IN ('done', 'skipped', 'failed', 'blocked', 'needs_human'))
                 AND (t.status = 'blocked' OR EXISTS (
                     SELECT 1 FROM events w WHERE w.task_id = t.id AND w.kind = e.kind
                       AND json_extract(w.payload, '$.to') = 'in_progress'))
               ORDER BY e.created_at DESC, e.rowid DESC LIMIT ?2"#,
            workspace_id,
            most
        )
        .fetch_all(&self.pool)
        .await?;
        let mut tasks = Vec::with_capacity(rows.len());
        for row in rows {
            match self.get_task(&row.id).await {
                Ok(task) => tasks.push((task, row.at)),
                // It was deleted in this moment.
                Err(StoreError::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(tasks)
    }

    /// All tasks of a project, ordered by milestone order, then task order.
    pub async fn list_tasks(&self, project_id: &str) -> StoreResult<Vec<Task>> {
        let rows = sqlx::query_as!(
            TaskRow,
            r#"SELECT t.id, k.task_key AS "key!: String", t.project_id, t.milestone_id, t.title,
                t.description, t.tags, t.size, t.way,
                t.scope_paths, t.context_files, t.acceptance_criteria, t.model, t.token_estimate,
                t.status, t.attempts, t.summary, t."order", t.commit_sha,
                t.status_reason, t.feedback, t.created_at, t.updated_at
               FROM tasks t JOIN task_keys k ON k.task_id = t.id
               LEFT JOIN milestones m ON m.id = t.milestone_id
               WHERE t.project_id = ?
               ORDER BY COALESCE(m."order", 9223372036854775807), t."order", t.id"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        let links = sqlx::query!(
            "SELECT d.task_id, d.depends_on_id FROM task_dependencies d
             JOIN tasks t ON t.id = d.task_id WHERE t.project_id = ?
             ORDER BY d.depends_on_id",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        let mut deps: HashMap<String, Vec<String>> = HashMap::new();
        for l in links {
            deps.entry(l.task_id).or_default().push(l.depends_on_id);
        }
        rows.into_iter()
            .map(|r| {
                let d = deps.remove(&r.id).unwrap_or_default();
                r.into_task(d)
            })
            .collect()
    }

    /// Like [`Store::list_tasks`], for deciding what can start: what a task needs from another project and is done there
    /// is left out. What is not done there stays, and holds the task.
    pub async fn list_tasks_to_start(&self, project_id: &str) -> StoreResult<Vec<Task>> {
        let mut tasks = self.list_tasks(project_id).await?;
        let there = sqlx::query!(
            "SELECT DISTINCT n.id, n.status FROM task_dependencies d
             JOIN tasks t ON t.id = d.task_id JOIN tasks n ON n.id = d.depends_on_id
             WHERE t.project_id = ? AND n.project_id <> t.project_id",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        let mut done = HashSet::new();
        for need in there {
            if parse::<TaskStatus>(&need.status)?.satisfies_dependency() {
                done.insert(need.id);
            }
        }
        for task in &mut tasks {
            task.depends_on.retain(|id| !done.contains(id));
        }
        Ok(tasks)
    }

    /// The tasks of other projects around a task: those that it needs, and those that need it.
    pub async fn tasks_elsewhere(
        &self,
        id: &str,
    ) -> StoreResult<(Vec<LinkedTask>, Vec<LinkedTask>)> {
        let rows = sqlx::query!(
            r#"SELECT o.id, o.project_id, k.task_key AS "key!: String", o.title, o.status,
                d.task_id = own.id AS "is_need!: bool"
               FROM tasks own
               JOIN task_dependencies d ON own.id IN (d.task_id, d.depends_on_id)
               JOIN tasks o ON o.id IN (d.task_id, d.depends_on_id) AND o.project_id <> own.project_id
               JOIN task_keys k ON k.task_id = o.id
               WHERE own.id = ? ORDER BY k.task_key"#,
            id
        )
        .fetch_all(&self.pool)
        .await?;
        let (mut needs, mut blocks) = (vec![], vec![]);
        for row in rows {
            let side = if row.is_need { &mut needs } else { &mut blocks };
            side.push(LinkedTask {
                id: row.id,
                project_id: row.project_id,
                key: row.key,
                title: row.title,
                status: parse(&row.status)?,
            });
        }
        Ok((needs, blocks))
    }

    /// Edits task fields. Only allowed while the task is editable
    /// (not running, not done).
    pub async fn update_task(&self, id: &str, patch: &TaskPatch) -> StoreResult<Task> {
        let current = self.get_task(id).await?;
        if !current.status.is_editable() {
            return Err(StoreError::Invalid(format!(
                "Task can't be edited while it is {}.",
                current.status
            )));
        }
        let title = patch.title.clone().unwrap_or(current.title);
        if title.trim().is_empty() {
            return Err(StoreError::Invalid("Task title cannot be empty.".into()));
        }
        let description = patch.description.clone().unwrap_or(current.description);
        let milestone_id = patch.milestone_id.clone().unwrap_or(current.milestone_id);
        let tags = to_json("tasks.tags", patch.tags.as_ref().unwrap_or(&current.tags))?;
        let size = patch.size.unwrap_or(current.size).as_str();
        let scope = to_json(
            "tasks.scope_paths",
            patch.scope_paths.as_ref().unwrap_or(&current.scope_paths),
        )?;
        let ctx = to_json(
            "tasks.context_files",
            patch
                .context_files
                .as_ref()
                .unwrap_or(&current.context_files),
        )?;
        let ac = to_json(
            "tasks.acceptance_criteria",
            patch
                .acceptance_criteria
                .as_ref()
                .unwrap_or(&current.acceptance_criteria),
        )?;
        let model = patch.model.clone().unwrap_or(current.model);
        let estimate = patch.token_estimate.unwrap_or(current.token_estimate);
        let order = patch.order.unwrap_or(current.order);
        let now = now_ms();

        let mut tx = self.begin_write().await?;
        sqlx::query!(
            r#"UPDATE tasks SET title = ?, description = ?, milestone_id = ?, tags = ?, size = ?,
                scope_paths = ?, context_files = ?, acceptance_criteria = ?, model = ?,
                token_estimate = ?, "order" = ?, updated_at = ?
               WHERE id = ? AND status NOT IN ('in_progress', 'verifying')"#,
            title,
            description,
            milestone_id,
            tags,
            size,
            scope,
            ctx,
            ac,
            model,
            estimate,
            order,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if let Some(deps) = &patch.depends_on {
            replace_dependencies(&mut tx, id, deps).await?;
            refuse_circle(&mut tx, id).await?;
        }
        let fields = serde_json::to_value(patch).unwrap_or_default();
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::TASK_EDITED,
                Some(&current.project_id),
                Some(id),
                json!({ "fields": fields }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_task(id).await
    }

    /// Moves a task to `to`, enforcing the state machine, and records an
    /// event. `reason` is stored on the task (cleared when `None`).
    pub async fn set_task_status(
        &self,
        id: &str,
        to: TaskStatus,
        reason: Option<&str>,
    ) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        change_status(&mut tx, id, to, reason).await?;
        tx.commit().await?;
        self.get_task(id).await
    }

    /// Moves a task to `verifying`, unless a message of the user waits for a session to read it. False
    /// when one does. From then on none is accepted, so none can come in between.
    pub async fn begin_check(&self, id: &str) -> StoreResult<bool> {
        let mut tx = self.begin_write().await?;
        let unread = sqlx::query_scalar!(
            "SELECT COUNT(*) FROM task_messages WHERE task_id = ? AND heard_at IS NULL",
            id
        )
        .fetch_one(&mut *tx)
        .await?;
        if unread > 0 {
            return Ok(false);
        }
        change_status(&mut tx, id, TaskStatus::Verifying, None).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Increments the attempt counter and returns the new value.
    pub async fn increment_task_attempts(&self, id: &str) -> StoreResult<i64> {
        let now = now_ms();
        let attempts = sqlx::query_scalar!(
            "UPDATE tasks SET attempts = attempts + 1, updated_at = ? WHERE id = ? RETURNING attempts",
            now,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("task", id))?;
        Ok(attempts)
    }

    /// Resets the attempt counter (manual retry from the UI).
    pub async fn reset_task_attempts(&self, id: &str) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE tasks SET attempts = 0, updated_at = ? WHERE id = ?",
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Keeps what the person said about a task, or forgets it.
    pub async fn set_task_feedback(&self, id: &str, feedback: Option<&str>) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE tasks SET feedback = ?, updated_at = ? WHERE id = ?",
            feedback,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records the summary and commit of a finished task.
    pub async fn set_task_result(
        &self,
        id: &str,
        summary: Option<&str>,
        commit_sha: Option<&str>,
    ) -> StoreResult<()> {
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE tasks SET summary = ?, commit_sha = ?, updated_at = ? WHERE id = ?",
            summary,
            commit_sha,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("task", id));
        }
        Ok(())
    }

    /// Puts tasks of one milestone in the order of `ids`. They share the places they have now, so
    /// the milestone's other tasks stay where they are.
    pub async fn reorder_tasks(&self, project_id: &str, ids: &[String]) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        let all = sqlx::query!(
            r#"SELECT id, milestone_id, "order" FROM tasks WHERE project_id = ? ORDER BY "order", id"#,
            project_id
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut milestones = HashSet::new();
        for id in ids {
            let task = all.iter().find(|t| &t.id == id);
            let task = task.ok_or_else(|| StoreError::not_found("task", id))?;
            milestones.insert(task.milestone_id.as_deref());
        }
        let named: HashSet<&String> = ids.iter().collect();
        if milestones.len() != 1 || named.len() != ids.len() {
            return Err(StoreError::Invalid(
                "Only tasks of the same milestone can change places.".into(),
            ));
        }
        let mut moved = ids.iter();
        let now = now_ms();
        let own = all
            .iter()
            .filter(|t| milestones.contains(&t.milestone_id.as_deref()));
        for (place, task) in (0_i64..).zip(own) {
            let id = if named.contains(&task.id) {
                moved.next().unwrap_or(&task.id)
            } else {
                &task.id
            };
            sqlx::query!(
                r#"UPDATE tasks SET "order" = ?, updated_at = ? WHERE id = ? AND "order" <> ?"#,
                place,
                now,
                id,
                place
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Adds a task that the user wrote, as the last one of its milestone.
    pub async fn add_own_task(&self, new: &NewTask) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        let order = sqlx::query_scalar!(
            r#"SELECT COALESCE(MAX("order") + 1, 0) AS "order!: i64" FROM tasks WHERE milestone_id = ?"#,
            new.milestone_id
        )
        .fetch_one(&mut *tx)
        .await?;
        let new = NewTask {
            order,
            ..new.clone()
        };
        let id = insert_task(&mut tx, &new).await?;
        replace_dependencies(&mut tx, &id, &new.depends_on).await?;
        tx.commit().await?;
        self.has_work_again(&new.project_id).await?;
        self.get_task(&id).await
    }

    /// Deletes a task on which nobody has worked, and its milestone when that is empty then.
    pub async fn delete_new_task(&self, task: &Task) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        let done = sqlx::query!(
            "DELETE FROM tasks WHERE id = ?1 AND status IN ('todo', 'ready', 'blocked')
             AND NOT EXISTS (SELECT 1 FROM runs WHERE task_id = ?1)",
            task.id
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            let why = format!(
                "{} was worked on already. Skip it instead: what it did stays.",
                task.key
            );
            return Err(StoreError::Invalid(why));
        }
        sqlx::query!(
            "DELETE FROM milestones WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM tasks WHERE milestone_id = ?1)",
            task.milestone_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Notes that the user took the finished work of a task out of their folder. Its commit is kept, so it can come back.
    pub async fn note_taken_out(&self, id: &str, why: &str) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        move_status(&mut tx, id, TaskStatus::roll_back, Some(why)).await?;
        tx.commit().await?;
        self.get_task(id).await
    }

    /// Notes that work which was taken out is in the folder again.
    pub async fn note_put_back(&self, id: &str) -> StoreResult<Task> {
        let mut tx = self.begin_write().await?;
        move_status(&mut tx, id, TaskStatus::bring_back, None).await?;
        tx.commit().await?;
        self.get_task(id).await
    }

    /// The projects with a task that needs the user although its work has a commit: it can wait for its branch.
    pub async fn projects_with_waiting_work(&self) -> StoreResult<Vec<String>> {
        let ids = sqlx::query_scalar!(
            "SELECT DISTINCT project_id FROM tasks WHERE status = 'needs_human' AND commit_sha IS NOT NULL ORDER BY 1"
        );
        Ok(ids.fetch_all(&self.pool).await?)
    }

    /// Deletes a task. Tasks that depend on it lose that dependency.
    pub async fn delete_task(&self, id: &str) -> StoreResult<()> {
        let done = sqlx::query!("DELETE FROM tasks WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("task", id));
        }
        Ok(())
    }
}

/// Moves a task to `to` inside a write that is going on, and records an event.
async fn change_status(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: &str,
    to: TaskStatus,
    reason: Option<&str>,
) -> StoreResult<()> {
    move_status(tx, id, |from| from.transition(to), reason).await
}

/// Gives a task the status that `next` allows from the one it has, and records an event.
pub(crate) async fn move_status(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: &str,
    next: impl FnOnce(TaskStatus) -> Result<TaskStatus, TransitionError>,
    reason: Option<&str>,
) -> StoreResult<()> {
    let row = sqlx::query!("SELECT status, project_id FROM tasks WHERE id = ?", id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| StoreError::not_found("task", id))?;
    let from: TaskStatus = parse(&row.status)?;
    let to = next(from)?;
    let now = now_ms();
    let to_str = to.as_str();
    sqlx::query!(
        "UPDATE tasks SET status = ?, status_reason = ?, updated_at = ? WHERE id = ?",
        to_str,
        reason,
        now,
        id
    )
    .execute(&mut **tx)
    .await?;
    if from != to {
        insert_event(
            tx,
            &NewEvent::new(
                event_kinds::TASK_STATUS,
                Some(&row.project_id),
                Some(id),
                json!({ "from": from, "to": to, "reason": reason }),
            ),
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    fn new_task(project_id: &str, id: &str, deps: &[&str]) -> NewTask {
        NewTask {
            id: Some(id.into()),
            project_id: project_id.into(),
            title: format!("Task {id}"),
            tags: vec!["db".into()],
            scope_paths: vec!["src/**".into()],
            acceptance_criteria: vec!["it works".into()],
            depends_on: deps.iter().map(|d| (*d).to_owned()).collect(),
            token_estimate: 5000,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn tasks_written_by_hand_make_no_circle_and_go_only_while_they_are_new() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let mut new = new_task(&p.id, "a", &[]);
        store.create_task(&new).await.unwrap();
        new = new_task(&p.id, "b", &["a"]);
        store.add_own_task(&new).await.unwrap();
        let c = store.add_own_task(&new_task(&p.id, "c", &["b"])).await;
        let waits_for = |id: &str| TaskPatch {
            depends_on: Some(vec![id.into()]),
            ..Default::default()
        };
        let circle = store.update_task("a", &waits_for("c")).await;
        assert!(circle
            .unwrap_err()
            .to_string()
            .contains("wait for each other"));
        assert!(store.get_task("a").await.unwrap().depends_on.is_empty());
        store.delete_new_task(&c.unwrap()).await.unwrap();
        assert!(store.get_task("c").await.is_err());
        // With a run there is something to lose.
        let run = crate::NewRun {
            project_id: p.id.clone(),
            task_id: Some("b".into()),
            kind: lodestone_domain::RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        store.create_run(&run).await.unwrap();
        let b = store.get_task("b").await.unwrap();
        assert!(store.delete_new_task(&b).await.is_err());
    }

    #[tokio::test]
    async fn batch_create_with_forward_dependencies() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        // b is inserted before a, yet depends on it.
        let ids = store
            .create_tasks(&[new_task(&p.id, "b", &["a"]), new_task(&p.id, "a", &[])])
            .await
            .unwrap();
        assert_eq!(ids, ["b", "a"]);
        let b = store.get_task("b").await.unwrap();
        assert_eq!(b.depends_on, ["a"]);
        assert_eq!(b.tags, ["db"]);
        assert_eq!(b.status, TaskStatus::Todo);
        let all = store.list_tasks(&p.id).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all.iter().find(|t| t.id == "b").unwrap().depends_on, ["a"]);
    }

    #[tokio::test]
    async fn only_what_happens_now_is_listed() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        for id in ["waits", "runs", "stands", "old", "new", "plain"] {
            store.create_task(&new_task(&p.id, id, &[])).await.unwrap();
        }
        let steps = |id: &str| match id {
            "waits" => vec!["ready"],
            "runs" => vec!["ready", "in_progress"],
            "stands" => vec!["ready", "in_progress", "needs_human"],
            _ => vec!["ready", "in_progress", "verifying", "done"],
        };
        for id in ["waits", "runs", "stands", "old", "new", "plain"] {
            for to in steps(id) {
                let to = to.parse().unwrap();
                store.set_task_status(id, to, None).await.unwrap();
            }
        }
        for (id, at) in [("old", 1), ("new", 2)] {
            let result = store.set_task_result(id, None, Some("abc"));
            result.await.unwrap();
            let set = sqlx::query("UPDATE tasks SET updated_at = ? WHERE id = ?");
            set.bind(at).bind(id).execute(&store.pool).await.unwrap();
        }
        let ids = |tasks: Vec<Task>| tasks.into_iter().map(|t| t.id).collect::<Vec<_>>();
        let now = store.list_tasks_now(&p.workspace_id, 1).await.unwrap();
        assert_eq!(ids(now), ["new", "runs", "stands"]);
        let now = store.list_tasks_now(&p.workspace_id, 9).await.unwrap();
        assert_eq!(ids(now), ["new", "old", "runs", "stands"]);
        let none = store.list_tasks_now("elsewhere", 9).await.unwrap();
        assert!(none.is_empty());
    }

    #[tokio::test]
    async fn what_ended_last_is_listed_by_the_time_its_work_ended() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let worked = |end: &'static str| vec!["ready", "in_progress", end];
        let all = [
            ("done", vec!["ready", "in_progress", "verifying", "done"]),
            ("stuck", worked("needs_human")),
            ("failed", worked("failed")),
            (
                "decided",
                vec!["ready", "in_progress", "needs_human", "done"],
            ),
            ("again", vec!["ready", "in_progress", "failed", "ready"]),
            ("blocked", vec!["ready", "blocked"]),
            ("stopped", vec!["ready", "in_progress", "ready", "skipped"]),
            ("never", vec!["ready", "skipped"]),
            ("by_hand", vec!["ready", "done"]),
            ("runs", vec!["ready", "in_progress"]),
        ];
        let mut at = 0;
        for (id, steps) in &all {
            store.create_task(&new_task(&p.id, id, &[])).await.unwrap();
            for to in steps {
                store
                    .set_task_status(id, to.parse().unwrap(), None)
                    .await
                    .unwrap();
                at += 1;
                let set = sqlx::query(
                    "UPDATE events SET created_at = ? WHERE task_id = ? AND created_at > 1000",
                );
                set.bind(at).bind(id).execute(&store.pool).await.unwrap();
            }
        }
        // What is changed later is no new end.
        store.set_task_result("done", None, None).await.unwrap();
        let ended = |list: Vec<(Task, i64)>| {
            let of = |(t, at): (Task, i64)| (t.id, at);
            list.into_iter().map(of).collect::<Vec<_>>()
        };
        let found = store.list_tasks_ended(&p.workspace_id, 20).await.unwrap();
        let want = [
            ("stopped", 24),
            ("blocked", 20),
            // When it needed somebody, and not when the user decided.
            ("decided", 13),
            ("failed", 10),
            ("stuck", 7),
            ("done", 4),
        ];
        assert_eq!(ended(found), want.map(|(id, at)| (id.to_owned(), at)));
        let two = store.list_tasks_ended(&p.workspace_id, 2).await.unwrap();
        assert_eq!(two.len(), 2);
        assert!(store.list_tasks_ended("else", 9).await.unwrap().is_empty());
        // Changes of one moment keep their order, which their ids do not know.
        let same = sqlx::query("UPDATE events SET created_at = 7, id = 1000 - rowid");
        same.execute(&store.pool).await.unwrap();
        let found = store.list_tasks_ended(&p.workspace_id, 20).await.unwrap();
        assert_eq!(ended(found), want.map(|(id, _)| (id.to_owned(), 7)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn parallel_status_changes_all_succeed() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let mut workers = Vec::new();
        for id in ["a", "b", "c"] {
            store.create_task(&new_task(&p.id, id, &[])).await.unwrap();
            let store = store.clone();
            workers.push(tokio::spawn(async move {
                for n in 0..100 {
                    let to = [TaskStatus::Ready, TaskStatus::Todo][n % 2];
                    store.set_task_status(id, to, None).await.unwrap();
                }
            }));
        }
        for w in workers {
            w.await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_task_number_is_never_used_again() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store
            .create_tasks(&[new_task(&p.id, "a", &[]), new_task(&p.id, "b", &[])])
            .await
            .unwrap();
        assert_eq!(store.get_task("b").await.unwrap().key, "GYM-2");
        store.delete_task("b").await.unwrap();
        let c = store.create_task(&new_task(&p.id, "c", &[])).await.unwrap();
        assert_eq!(c.key, "GYM-3");
        let keys: Vec<_> = store.list_tasks(&p.id).await.unwrap();
        let keys: Vec<_> = keys.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["GYM-1", "GYM-3"]);
    }

    #[tokio::test]
    async fn activity_names_the_task_by_its_key_of_today() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store.create_task(&new_task(&p.id, "a", &[])).await.unwrap();
        store
            .set_task_status("a", TaskStatus::Ready, None)
            .await
            .unwrap();
        store
            .update_project_info(&p.id, "Gym", "", "fit")
            .await
            .unwrap();
        let events = store.list_project_events(&p.id, 10).await.unwrap();
        assert_eq!(events[0].task_key.as_deref(), Some("FIT-1"));
        assert_eq!(events[1].task_key, None, "the project's own event");
        assert_eq!(store.list_recent_events(1).await.unwrap()[0], events[0]);
        assert_eq!(store.list_task_events("a").await.unwrap()[0], events[0]);
    }

    #[tokio::test]
    async fn unknown_dependency_is_rejected() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let err = store
            .create_task(&new_task(&p.id, "x", &["ghost"]))
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Sqlx(_)), "{err:?}");
    }

    #[tokio::test]
    async fn status_transitions_and_events() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store.create_task(&new_task(&p.id, "a", &[])).await.unwrap();
        store
            .set_task_status("a", TaskStatus::Ready, None)
            .await
            .unwrap();
        store
            .set_task_status("a", TaskStatus::InProgress, None)
            .await
            .unwrap();
        let err = store
            .set_task_status("a", TaskStatus::Todo, None)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Transition(_)));
        let t = store
            .set_task_status("a", TaskStatus::NeedsHuman, Some("out of attempts"))
            .await
            .unwrap();
        assert_eq!(t.status_reason.as_deref(), Some("out of attempts"));
        let events = store.list_task_events("a").await.unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[2].payload["to"], "needs_human");
    }

    #[tokio::test]
    async fn edit_only_when_editable() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store.create_task(&new_task(&p.id, "a", &[])).await.unwrap();
        store.create_task(&new_task(&p.id, "b", &[])).await.unwrap();
        let t = store
            .update_task(
                "b",
                &TaskPatch {
                    title: Some("Renamed".into()),
                    depends_on: Some(vec!["a".into()]),
                    size: Some(TaskSize::L),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(t.title, "Renamed");
        assert_eq!(t.depends_on, ["a"]);
        assert_eq!(t.size, TaskSize::L);

        store
            .set_task_status("b", TaskStatus::Ready, None)
            .await
            .unwrap();
        store
            .set_task_status("b", TaskStatus::InProgress, None)
            .await
            .unwrap();
        assert!(matches!(
            store.update_task("b", &TaskPatch::default()).await,
            Err(StoreError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn self_dependency_rejected() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store.create_task(&new_task(&p.id, "a", &[])).await.unwrap();
        let err = store
            .update_task(
                "a",
                &TaskPatch {
                    depends_on: Some(vec!["a".into()]),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Invalid(_)));
    }

    #[tokio::test]
    async fn attempts_result_delete() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store.create_task(&new_task(&p.id, "a", &[])).await.unwrap();
        store
            .create_task(&new_task(&p.id, "b", &["a"]))
            .await
            .unwrap();
        assert_eq!(store.increment_task_attempts("a").await.unwrap(), 1);
        assert_eq!(store.increment_task_attempts("a").await.unwrap(), 2);
        store.reset_task_attempts("a").await.unwrap();
        store
            .set_task_result("a", Some("did it"), Some("abc123"))
            .await
            .unwrap();
        let a = store.get_task("a").await.unwrap();
        assert_eq!((a.attempts, a.summary.as_deref()), (0, Some("did it")));

        store.delete_task("a").await.unwrap();
        assert!(store.get_task("b").await.unwrap().depends_on.is_empty());
    }

    #[tokio::test]
    async fn tasks_change_places_only_among_themselves() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        for title in ["one", "two"] {
            let milestone = store
                .create_milestone(&crate::NewMilestone {
                    project_id: p.id.clone(),
                    title: title.into(),
                    order: i64::from(title == "two"),
                    ..Default::default()
                })
                .await
                .unwrap();
            for (order, name) in (0..).zip(["a", "b", "c", "d"]) {
                let task = NewTask {
                    milestone_id: Some(milestone.id.clone()),
                    order,
                    ..new_task(&p.id, &format!("{title}-{name}"), &[])
                };
                store.create_task(&task).await.unwrap();
            }
        }
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        // `b` has started, so the board does not name it: it keeps its place.
        store
            .reorder_tasks(&p.id, &ids(&["one-d", "one-a", "one-c"]))
            .await
            .unwrap();
        let now = store.list_tasks(&p.id).await.unwrap();
        let now: Vec<_> = now.iter().map(|t| (t.id.as_str(), t.order)).collect();
        assert_eq!(
            now[..4],
            [("one-d", 0), ("one-b", 1), ("one-a", 2), ("one-c", 3)]
        );
        assert_eq!(
            now[4..].iter().map(|t| t.1).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );

        for wrong in [
            &["one-a", "two-a"][..],
            &["one-a", "one-a"],
            &["one-a", "ghost"],
            &[],
        ] {
            let refused = store.reorder_tasks(&p.id, &ids(wrong)).await;
            assert!(refused.is_err(), "{wrong:?}");
        }
        assert!(store
            .reorder_tasks("other", &ids(&["one-a"]))
            .await
            .is_err());
        let after = store.list_tasks(&p.id).await.unwrap();
        assert_eq!(after[0].id, "one-d", "nothing moved");
    }
}
