//! Project repository.

use lodestone_domain::{keys, Project, ProjectSettings, ProjectStatus};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::change_sets::forget_plans_with;
use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::{from_json, parse, to_json};
use crate::spent::keep_usage;
use crate::{new_id, now_ms, valid_name, Store, StoreError, StoreResult};

/// Input for a new project.
#[derive(Debug, Clone)]
pub struct NewProject {
    /// Owning workspace.
    pub workspace_id: String,
    /// Display name.
    pub name: String,
    /// Absolute folder on disk.
    pub root_path: String,
    /// Optional stack hint.
    pub stack_hint: String,
    /// Initial settings.
    pub settings: ProjectSettings,
}

struct ProjectRow {
    id: String,
    workspace_id: String,
    name: String,
    root_path: String,
    stack_hint: String,
    key_prefix: String,
    status: String,
    status_reason: Option<String>,
    settings: String,
    trusted_at: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<ProjectRow> for Project {
    type Error = StoreError;

    fn try_from(r: ProjectRow) -> StoreResult<Self> {
        Ok(Project {
            id: r.id,
            workspace_id: r.workspace_id,
            name: r.name,
            root_path: r.root_path,
            stack_hint: r.stack_hint,
            key_prefix: r.key_prefix,
            status: parse(&r.status)?,
            status_reason: r.status_reason,
            settings: from_json("projects.settings", &r.settings)?,
            trusted_at: r.trusted_at,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

/// A task key prefix for `name` that no other project of the workspace has.
async fn free_prefix(
    conn: &mut SqliteConnection,
    workspace_id: &str,
    name: &str,
) -> StoreResult<String> {
    let taken = sqlx::query_scalar!(
        "SELECT key_prefix FROM projects WHERE workspace_id = ?",
        workspace_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(keys::prefix_for(name, |p| taken.iter().any(|t| t == p)))
}

impl Store {
    /// Gives a prefix to projects from before task keys existed, oldest first.
    pub(crate) async fn fill_key_prefixes(&self) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        let projects = sqlx::query!(
            "SELECT id, workspace_id, name FROM projects WHERE key_prefix = '' ORDER BY created_at, id"
        )
        .fetch_all(&mut *tx)
        .await?;
        for p in projects {
            let prefix = free_prefix(&mut tx, &p.workspace_id, &p.name).await?;
            sqlx::query!(
                "UPDATE projects SET key_prefix = ? WHERE id = ?",
                prefix,
                p.id
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Creates a project in `draft` status. A folder can belong to one project only: two would
    /// share its branches and worktrees. `root_path` must already be resolved, so that one
    /// folder has one spelling.
    pub async fn create_project(&self, input: &NewProject) -> StoreResult<Project> {
        let name = valid_name("Project", &input.name)?;
        input.settings.validate().map_err(StoreError::Invalid)?;
        if input.root_path.trim().is_empty() {
            return Err(StoreError::Invalid(
                "Choose a folder for the project.".into(),
            ));
        }
        self.get_workspace(&input.workspace_id).await?;
        let id = new_id();
        let now = now_ms();
        let settings = to_json("projects.settings", &input.settings)?;
        let status = ProjectStatus::Draft.as_str();
        let mut tx = self.begin_write().await?;
        let owner = sqlx::query_scalar!(
            "SELECT name FROM projects WHERE root_path = ?",
            input.root_path
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(owner) = owner {
            return Err(StoreError::Invalid(format!(
                "That folder already belongs to the project {owner}."
            )));
        }
        let key_prefix = free_prefix(&mut tx, &input.workspace_id, &name).await?;
        sqlx::query!(
            "INSERT INTO projects (id, workspace_id, name, root_path, stack_hint, key_prefix, status, settings, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            id,
            input.workspace_id,
            name,
            input.root_path,
            input.stack_hint,
            key_prefix,
            status,
            settings,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::PROJECT_CHANGED,
                Some(&id),
                None,
                json!({ "action": "created", "name": name }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_project(&id).await
    }

    /// Loads one project.
    pub async fn get_project(&self, id: &str) -> StoreResult<Project> {
        let row = sqlx::query_as!(
            ProjectRow,
            "SELECT id, workspace_id, name, root_path, stack_hint, key_prefix, status, status_reason, settings, trusted_at, created_at, updated_at
             FROM projects WHERE id = ?",
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("project", id))?;
        row.try_into()
    }

    /// The project in this folder, when there is one.
    pub async fn project_in(&self, folder: &std::path::Path) -> StoreResult<Option<Project>> {
        let path = folder.to_string_lossy();
        let path = path.as_ref();
        let id = sqlx::query_scalar!(
            r#"SELECT id AS "id!: String" FROM projects WHERE root_path = ?"#,
            path
        );
        match id.fetch_optional(&self.pool).await? {
            Some(id) => self.get_project(&id).await.map(Some),
            None => Ok(None),
        }
    }

    /// Projects in a workspace, most recently updated first.
    pub async fn list_projects(&self, workspace_id: &str) -> StoreResult<Vec<Project>> {
        let rows = sqlx::query_as!(
            ProjectRow,
            "SELECT id, workspace_id, name, root_path, stack_hint, key_prefix, status, status_reason, settings, trusted_at, created_at, updated_at
             FROM projects WHERE workspace_id = ? ORDER BY updated_at DESC, id",
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Project::try_from).collect()
    }

    /// Projects in a given status across all workspaces.
    pub async fn list_projects_by_status(
        &self,
        status: ProjectStatus,
    ) -> StoreResult<Vec<Project>> {
        let status = status.as_str();
        let rows = sqlx::query_as!(
            ProjectRow,
            "SELECT id, workspace_id, name, root_path, stack_hint, key_prefix, status, status_reason, settings, trusted_at, created_at, updated_at
             FROM projects WHERE status = ? ORDER BY updated_at DESC, id",
            status
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Project::try_from).collect()
    }

    /// Updates name, stack hint and the prefix of the task keys.
    pub async fn update_project_info(
        &self,
        id: &str,
        name: &str,
        stack_hint: &str,
        key_prefix: &str,
    ) -> StoreResult<Project> {
        let name = valid_name("Project", name)?;
        let key_prefix = keys::parse_prefix(key_prefix).map_err(StoreError::Invalid)?;
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        let owner = sqlx::query_scalar!(
            "SELECT name FROM projects WHERE key_prefix = ? AND id <> ?
                AND workspace_id = (SELECT workspace_id FROM projects WHERE id = ?)",
            key_prefix,
            id,
            id
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(owner) = owner {
            return Err(StoreError::Invalid(format!(
                "The project {owner} already uses the prefix {key_prefix}."
            )));
        }
        let done = sqlx::query!(
            "UPDATE projects SET name = ?, stack_hint = ?, key_prefix = ?, updated_at = ? WHERE id = ?",
            name,
            stack_hint,
            key_prefix,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("project", id));
        }
        tx.commit().await?;
        self.get_project(id).await
    }

    /// Replaces a project's settings.
    pub async fn update_project_settings(
        &self,
        id: &str,
        settings: &ProjectSettings,
    ) -> StoreResult<Project> {
        settings.validate().map_err(StoreError::Invalid)?;
        let raw = to_json("projects.settings", settings)?;
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE projects SET settings = ?, updated_at = ? WHERE id = ?",
            raw,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("project", id));
        }
        self.get_project(id).await
    }

    /// Keeps that the user allowed the project's own commands to run. The first time counts.
    pub async fn trust_project(&self, id: &str) -> StoreResult<Project> {
        let project = self.get_project(id).await?;
        if project.trusted_at.is_some() {
            return Ok(project);
        }
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        sqlx::query!("UPDATE projects SET trusted_at = ? WHERE id = ?", now, id)
            .execute(&mut *tx)
            .await?;
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::PROJECT_CHANGED,
                Some(id),
                None,
                json!({ "action": "trusted", "name": project.name }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_project(id).await
    }

    /// Moves a project to `to`, enforcing the state machine, and records an event. `reason` is
    /// stored on the project (cleared when `None`).
    pub async fn set_project_status(
        &self,
        id: &str,
        to: ProjectStatus,
        reason: Option<&str>,
    ) -> StoreResult<Project> {
        let mut tx = self.begin_write().await?;
        let current = sqlx::query_scalar!("SELECT status FROM projects WHERE id = ?", id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| StoreError::not_found("project", id))?;
        let from: ProjectStatus = parse(&current)?;
        from.transition(to)?;
        let to_str = to.as_str();
        let now = now_ms();
        sqlx::query!(
            "UPDATE projects SET status = ?, status_reason = ?, updated_at = ? WHERE id = ?",
            to_str,
            reason,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if from != to {
            insert_event(
                &mut tx,
                &NewEvent::new(
                    event_kinds::PROJECT_STATUS,
                    Some(id),
                    None,
                    json!({ "from": from, "to": to, "reason": reason }),
                ),
            )
            .await?;
        }
        tx.commit().await?;
        self.get_project(id).await
    }

    /// Deletes a project's records (not its files).
    pub async fn delete_project(&self, id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "DELETE FROM budgets WHERE scope IN ('project', 'task') AND scope_id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
        keep_usage(&mut tx, None, Some(id)).await?;
        forget_plans_with(&mut tx, id).await?;
        let name = sqlx::query_scalar!("DELETE FROM projects WHERE id = ? RETURNING name", id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| StoreError::not_found("project", id))?;
        // Not linked to the project: its own events are deleted with it.
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::PROJECT_CHANGED,
                None,
                None,
                json!({ "project_id": id, "action": "deleted", "name": name }),
            ),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Progress and usage numbers for a project card.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ProjectStats {
    /// Project id.
    pub project_id: String,
    /// All tasks.
    pub tasks_total: i64,
    /// Tasks `done` or `skipped`.
    pub tasks_done: i64,
    /// Total usage of every run.
    pub usage: lodestone_domain::Usage,
    /// Time of the latest event, if any.
    pub last_activity: Option<i64>,
}

impl Store {
    /// Stats for every project of a workspace.
    pub async fn project_stats(&self, workspace_id: &str) -> StoreResult<Vec<ProjectStats>> {
        let rows = sqlx::query!(
            r#"SELECT p.id AS "id!",
                (SELECT COUNT(*) FROM tasks t WHERE t.project_id = p.id) AS "tasks_total!: i64",
                (SELECT COUNT(*) FROM tasks t WHERE t.project_id = p.id AND t.status IN ('done', 'skipped')) AS "tasks_done!: i64",
                (SELECT MAX(e.created_at) FROM events e WHERE e.project_id = p.id) AS "last_activity: i64"
               FROM projects p WHERE p.workspace_id = ?"#,
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let usage = self.usage_for_project(&r.id).await?;
            out.push(ProjectStats {
                project_id: r.id,
                tasks_total: r.tasks_total,
                tasks_done: r.tasks_done,
                usage,
                last_activity: r.last_activity,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_util::temp_store;
    use lodestone_domain::BudgetScope;

    /// Creates a workspace + project for tests.
    pub(crate) async fn seed_project(store: &Store) -> Project {
        let ws = store.create_workspace("W", "").await.unwrap();
        store
            .create_project(&NewProject {
                workspace_id: ws.id,
                name: "Gym".into(),
                root_path: "/tmp/gym".into(),
                stack_hint: "Rust".into(),
                settings: ProjectSettings::default(),
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn create_and_update() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        assert_eq!(p.status, ProjectStatus::Draft);
        assert_eq!(p.settings, ProjectSettings::default());

        let mut settings = p.settings.clone();
        settings.concurrency = 2;
        let p2 = store
            .update_project_settings(&p.id, &settings)
            .await
            .unwrap();
        assert_eq!(p2.settings.concurrency, 2);

        let p3 = store
            .update_project_info(&p.id, "Gym 2", "TS", "GYM")
            .await
            .unwrap();
        assert_eq!(p3.name, "Gym 2");
        assert_eq!(store.list_projects(&p.workspace_id).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn trust_is_given_once_and_never_at_the_start() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        assert_eq!(p.trusted_at, None);
        let first = store.trust_project(&p.id).await.unwrap().trusted_at;
        assert!(first.is_some());
        let again = store.trust_project(&p.id).await.unwrap().trusted_at;
        assert_eq!(again, first);
        let events = store.list_project_events(&p.id, 10).await.unwrap();
        let trusted = events.iter().filter(|e| e.payload["action"] == "trusted");
        assert_eq!(trusted.count(), 1);
    }

    #[tokio::test]
    async fn status_follows_state_machine() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let p = store
            .set_project_status(&p.id, ProjectStatus::Planning, None)
            .await
            .unwrap();
        assert_eq!(p.status, ProjectStatus::Planning);
        let err = store
            .set_project_status(&p.id, ProjectStatus::Completed, None)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Transition(_)));
        let events = store.list_project_events(&p.id, 10).await.unwrap();
        assert_eq!(events[0].kind, event_kinds::PROJECT_STATUS);
        assert_eq!(
            store
                .list_projects_by_status(ProjectStatus::Planning)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn a_status_keeps_its_reason_until_the_next_one() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let set = |to, reason| store.set_project_status(&p.id, to, reason);
        set(ProjectStatus::Running, None).await.unwrap();
        let paused = set(ProjectStatus::Paused, Some("GYM-1 needs you."))
            .await
            .unwrap();
        assert_eq!(paused.status_reason.as_deref(), Some("GYM-1 needs you."));
        let resumed = set(ProjectStatus::Running, None).await.unwrap();
        assert_eq!(resumed.status_reason, None);
    }

    #[tokio::test]
    async fn workspace_must_exist() {
        let (store, _dir) = temp_store().await;
        let err = store
            .create_project(&NewProject {
                workspace_id: "nope".into(),
                name: "x".into(),
                root_path: "/x".into(),
                stack_hint: String::new(),
                settings: ProjectSettings::default(),
            })
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::NotFound { .. }));
    }

    #[tokio::test]
    async fn a_folder_belongs_to_one_project() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let other = store.create_workspace("Other", "").await.unwrap();
        let mut again = NewProject {
            workspace_id: other.id,
            name: "Again".into(),
            root_path: p.root_path,
            stack_hint: String::new(),
            settings: ProjectSettings::default(),
        };
        let err = store.create_project(&again).await.unwrap_err();
        assert!(
            matches!(&err, StoreError::Invalid(m) if m.contains("Gym")),
            "{err}"
        );
        again.root_path = "/tmp/other".into();
        store.create_project(&again).await.unwrap();
    }

    #[tokio::test]
    async fn a_prefix_is_unique_in_its_workspace() {
        let (store, _dir) = temp_store().await;
        let gym = seed_project(&store).await;
        assert_eq!(gym.key_prefix, "GYM");
        let other = store.create_workspace("Other", "").await.unwrap();
        let add = |workspace_id: &str, name: &str| {
            let input = NewProject {
                workspace_id: workspace_id.into(),
                name: name.into(),
                root_path: format!("/tmp/{workspace_id}/{name}"),
                stack_hint: String::new(),
                settings: ProjectSettings::default(),
            };
            let store = store.clone();
            async move { store.create_project(&input).await.unwrap() }
        };
        let second = add(&gym.workspace_id, "gym-web").await;
        assert_eq!(second.key_prefix, "GYM2");
        assert_eq!(add(&other.id, "gym-api").await.key_prefix, "GYM");

        let edit =
            |prefix: &'static str| store.update_project_info(&second.id, &second.name, "", prefix);
        let err = edit("gym").await.unwrap_err();
        assert!(
            matches!(&err, StoreError::Invalid(m) if m.contains("The project Gym")),
            "{err}"
        );
        assert!(matches!(edit("a b").await, Err(StoreError::Invalid(_))));
        assert_eq!(edit("web").await.unwrap().key_prefix, "WEB");
        assert_eq!(edit("web").await.unwrap().key_prefix, "WEB", "its own");
    }

    #[tokio::test]
    async fn impossible_settings_rejected() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let settings = ProjectSettings {
            concurrency: 200,
            ..Default::default()
        };
        assert!(matches!(
            store.update_project_settings(&p.id, &settings).await,
            Err(StoreError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn delete_removes_budgets_and_leaves_a_trace() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        for scope in [BudgetScope::Project, BudgetScope::Task] {
            let set = store.set_limit(scope, Some(&p.id), Some(5));
            set.await.unwrap();
        }
        store.delete_project(&p.id).await.unwrap();
        assert_eq!(store.list_budgets().await.unwrap(), []);
        let last = &store.list_recent_events(1).await.unwrap()[0];
        assert_eq!(last.payload["action"], "deleted");
        assert_eq!(last.payload["name"], "Gym");
    }

    #[tokio::test]
    async fn delete_cascades() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store.delete_project(&p.id).await.unwrap();
        assert!(store.get_project(&p.id).await.is_err());
        assert!(store
            .list_project_events(&p.id, 10)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn stats_count_tasks_and_activity() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        for title in ["a", "b"] {
            store
                .create_task(&crate::NewTask {
                    id: Some(title.into()),
                    project_id: p.id.clone(),
                    title: title.into(),
                    ..Default::default()
                })
                .await
                .unwrap();
        }
        store
            .set_task_status("a", lodestone_domain::TaskStatus::Skipped, None)
            .await
            .unwrap();
        let stats = store.project_stats(&p.workspace_id).await.unwrap();
        assert_eq!(stats.len(), 1);
        assert_eq!((stats[0].tasks_total, stats[0].tasks_done), (2, 1));
        assert!(stats[0].last_activity.is_some());
    }
}
