//! Workspace repository.

use lodestone_domain::Workspace;
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::{from_json, to_json};
use crate::{new_id, now_ms, valid_name, Store, StoreError, StoreResult};

struct WorkspaceRow {
    id: String,
    name: String,
    description: String,
    default_settings: String,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<WorkspaceRow> for Workspace {
    type Error = StoreError;

    fn try_from(r: WorkspaceRow) -> StoreResult<Self> {
        Ok(Workspace {
            id: r.id,
            name: r.name,
            description: r.description,
            default_settings: from_json("workspaces.default_settings", &r.default_settings)?,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

impl Store {
    /// Creates a workspace.
    pub async fn create_workspace(&self, name: &str, description: &str) -> StoreResult<Workspace> {
        let name = valid_name("Workspace", name)?;
        let id = new_id();
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "INSERT INTO workspaces (id, name, description, default_settings, created_at, updated_at)
             VALUES (?, ?, ?, '{}', ?, ?)",
            id,
            name,
            description,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::WORKSPACE_CHANGED,
                None,
                None,
                json!({ "workspace_id": id, "action": "created", "name": name }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_workspace(&id).await
    }

    /// Loads one workspace.
    pub async fn get_workspace(&self, id: &str) -> StoreResult<Workspace> {
        let row = sqlx::query_as!(
            WorkspaceRow,
            "SELECT id, name, description, default_settings, created_at, updated_at
             FROM workspaces WHERE id = ?",
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("workspace", id))?;
        row.try_into()
    }

    /// All workspaces, by name.
    pub async fn list_workspaces(&self) -> StoreResult<Vec<Workspace>> {
        let rows = sqlx::query_as!(
            WorkspaceRow,
            "SELECT id, name, description, default_settings, created_at, updated_at
             FROM workspaces ORDER BY name COLLATE NOCASE, id"
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Workspace::try_from).collect()
    }

    /// Renames a workspace and updates its description.
    pub async fn update_workspace(
        &self,
        id: &str,
        name: &str,
        description: &str,
    ) -> StoreResult<Workspace> {
        let name = valid_name("Workspace", name)?;
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE workspaces SET name = ?, description = ?, updated_at = ? WHERE id = ?",
            name,
            description,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("workspace", id));
        }
        self.get_workspace(id).await
    }

    /// Replaces a workspace's default settings.
    pub async fn set_workspace_defaults(
        &self,
        id: &str,
        defaults: &serde_json::Value,
    ) -> StoreResult<Workspace> {
        let raw = to_json("workspaces.default_settings", defaults)?;
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE workspaces SET default_settings = ?, updated_at = ? WHERE id = ?",
            raw,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("workspace", id));
        }
        self.get_workspace(id).await
    }

    /// Deletes a workspace and (by cascade) its projects' records. Files on
    /// disk are never touched.
    pub async fn delete_workspace(&self, id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "DELETE FROM budgets WHERE (scope = 'workspace' AND scope_id = ?)
                OR (scope = 'project' AND scope_id IN (SELECT id FROM projects WHERE workspace_id = ?))
                OR (scope = 'task' AND scope_id IN (SELECT t.id FROM tasks t
                    JOIN projects p ON p.id = t.project_id WHERE p.workspace_id = ?))",
            id,
            id,
            id
        )
        .execute(&mut *tx)
        .await?;
        let done = sqlx::query!("DELETE FROM workspaces WHERE id = ?", id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("workspace", id));
        }
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::WORKSPACE_CHANGED,
                None,
                None,
                json!({ "workspace_id": id, "action": "deleted" }),
            ),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::BudgetScope;

    use crate::test_util::temp_store;
    use crate::StoreError;

    #[tokio::test]
    async fn crud() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("  Personal ", "mine").await.unwrap();
        assert_eq!(ws.name, "Personal");
        assert_eq!(store.list_workspaces().await.unwrap().len(), 1);

        let ws2 = store.update_workspace(&ws.id, "Work", "job").await.unwrap();
        assert_eq!(ws2.name, "Work");
        assert!(ws2.updated_at >= ws.updated_at);

        let defaults = serde_json::json!({ "concurrency": 2 });
        let ws3 = store
            .set_workspace_defaults(&ws.id, &defaults)
            .await
            .unwrap();
        assert_eq!(ws3.default_settings, defaults);

        store.delete_workspace(&ws.id).await.unwrap();
        assert!(matches!(
            store.get_workspace(&ws.id).await,
            Err(StoreError::NotFound { .. })
        ));
        assert_eq!(store.list_recent_events(10).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn delete_removes_every_budget_below_it() {
        let (store, _dir) = temp_store().await;
        let p = crate::projects::tests::seed_project(&store).await;
        store
            .create_task(&crate::NewTask {
                id: Some("t".into()),
                project_id: p.id.clone(),
                title: "t".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        for (scope, id) in [
            (BudgetScope::Workspace, p.workspace_id.as_str()),
            (BudgetScope::Project, p.id.as_str()),
            (BudgetScope::Task, "t"),
        ] {
            let budget = crate::budgets::tests::budget(scope, Some(id), 5);
            store.upsert_budget(&budget).await.unwrap();
        }
        store.delete_workspace(&p.workspace_id).await.unwrap();
        assert_eq!(store.list_budgets().await.unwrap(), []);
    }

    #[tokio::test]
    async fn very_long_name_rejected() {
        let (store, _dir) = temp_store().await;
        assert!(store.create_workspace(&"é".repeat(120), "").await.is_ok());
        assert!(matches!(
            store.create_workspace(&"é".repeat(121), "").await,
            Err(StoreError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn empty_name_rejected() {
        let (store, _dir) = temp_store().await;
        assert!(matches!(
            store.create_workspace("   ", "").await,
            Err(StoreError::Invalid(_))
        ));
    }
}
