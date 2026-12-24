//! What stands still in the database: tasks that wait for a person, and projects that are not worked on any more.

use lodestone_domain::{Id, ProjectStatus};

use crate::rows::parse;
use crate::{Store, StoreResult};

/// A task that goes on only when a person decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingTask {
    /// The task.
    pub id: Id,
    /// Its key, such as `BIL-5`.
    pub key: String,
    /// Its project.
    pub project_id: Id,
    /// The workspace of that project.
    pub workspace_id: Id,
    /// Why it waits.
    pub reason: Option<String>,
    /// The event with which it began to wait. Another one when it waits again later.
    pub since: Id,
}

/// A project whose work has ended for now: finished, or paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndedProject {
    /// The project.
    pub id: Id,
    /// Its workspace.
    pub workspace_id: Id,
    /// `completed` or `paused`.
    pub status: ProjectStatus,
    /// Why it is paused.
    pub reason: Option<String>,
    /// The event with which that began. Another one when it ends again later.
    pub since: Id,
    /// The change set of the task that ended last in it.
    pub change_id: Option<Id>,
}

impl Store {
    /// The tasks of all workspaces that need a person now. One that failed is not among them: it is tried again at once.
    pub async fn waiting_tasks(&self) -> StoreResult<Vec<WaitingTask>> {
        let rows = sqlx::query_as!(
            WaitingTask,
            r#"SELECT t.id, k.task_key AS "key!: String", t.project_id, p.workspace_id, t.status_reason AS reason,
                COALESCE((SELECT e.id FROM events e WHERE e.task_id = t.id AND e.kind = 'task.status_changed'
                    ORDER BY e.created_at DESC, e.rowid DESC LIMIT 1), '') AS "since!: String"
               FROM tasks t JOIN projects p ON p.id = t.project_id JOIN task_keys k ON k.task_id = t.id
               WHERE t.status IN ('needs_human', 'blocked')
               ORDER BY t.updated_at, t.id"#
        );
        Ok(rows.fetch_all(&self.pool).await?)
    }

    /// The projects of all workspaces that are finished or paused.
    pub async fn ended_projects(&self) -> StoreResult<Vec<EndedProject>> {
        let rows = sqlx::query!(
            r#"SELECT p.id, p.workspace_id, p.status, p.status_reason AS reason,
                COALESCE((SELECT e.id FROM events e WHERE e.project_id = p.id AND e.kind = 'project.status_changed'
                    ORDER BY e.created_at DESC, e.rowid DESC LIMIT 1), '') AS "since!: String",
                (SELECT c.change_set_id FROM change_set_parts c WHERE c.task_id =
                    (SELECT e.task_id FROM events e JOIN tasks t ON t.id = e.task_id
                     WHERE e.project_id = p.id AND e.kind = 'task.status_changed' AND t.status IN ('done', 'skipped')
                     ORDER BY e.created_at DESC, e.rowid DESC LIMIT 1)) AS "change_id?: String"
               FROM projects p WHERE p.status IN ('completed', 'paused')
               ORDER BY p.updated_at, p.id"#
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(EndedProject {
                    status: parse(&r.status)?,
                    id: r.id,
                    workspace_id: r.workspace_id,
                    reason: r.reason,
                    since: r.since,
                    change_id: r.change_id,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{ProjectStatus, TaskStatus};

    use crate::change_sets::testing::Three;

    #[tokio::test]
    async fn waiting_again_is_something_new() {
        let t = Three::new().await;
        let store = &t.s.store;
        let id = t.s.task(&t.lib, "Add a rate").await;
        assert!(store.waiting_tasks().await.unwrap().is_empty());
        let set = |to, why| store.set_task_status(&id, to, why);
        set(TaskStatus::Ready, None).await.unwrap();
        set(TaskStatus::Blocked, Some("No tests.")).await.unwrap();
        let first = store.waiting_tasks().await.unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!((&first[0].id, &first[0].project_id), (&id, &t.lib));
        assert_eq!(first[0].reason.as_deref(), Some("No tests."));
        assert_eq!(store.waiting_tasks().await.unwrap(), first);

        set(TaskStatus::Ready, None).await.unwrap();
        assert!(store.waiting_tasks().await.unwrap().is_empty());
        set(TaskStatus::Blocked, Some("No tests.")).await.unwrap();
        let second = store.waiting_tasks().await.unwrap();
        assert_ne!(second[0].since, first[0].since);
    }

    #[tokio::test]
    async fn a_project_that_ends_knows_the_change_it_worked_on() {
        let t = Three::new().await;
        let store = &t.s.store;
        let own = t.s.task(&t.lib, "Something else").await;
        let change = t.planned().await;
        let change = store.approve_change_set(&change.id, change.version).await;
        let change = store.start_change_set(&change.unwrap().id).await.unwrap();
        let part = change.parts.iter().find(|p| p.project_id == t.lib).unwrap();
        let part = part.task.as_ref().unwrap().id.clone();
        let set = |to, why| store.set_project_status(&t.lib, to, why);
        set(ProjectStatus::Running, None).await.unwrap();
        assert!(store.ended_projects().await.unwrap().is_empty());

        store
            .set_task_status(&part, TaskStatus::Skipped, None)
            .await
            .unwrap();
        set(ProjectStatus::Paused, Some("Done here."))
            .await
            .unwrap();
        let ended = store.ended_projects().await.unwrap();
        assert_eq!(ended.len(), 1);
        let first = &ended[0];
        assert_eq!((&first.id, first.status), (&t.lib, ProjectStatus::Paused));
        assert_eq!(first.reason.as_deref(), Some("Done here."));
        assert_eq!(first.change_id.as_ref(), Some(&change.id));

        // Then the work on its own task.
        set(ProjectStatus::Running, None).await.unwrap();
        store
            .set_task_status(&own, TaskStatus::Skipped, None)
            .await
            .unwrap();
        set(ProjectStatus::Completed, None).await.unwrap();
        let ended = store.ended_projects().await.unwrap();
        assert_eq!(ended[0].status, ProjectStatus::Completed);
        assert_eq!(ended[0].change_id, None);
        assert_ne!(ended[0].since, first.since);
    }
}
