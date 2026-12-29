//! Requests that are worked through step by step.

use lodestone_domain::walk::{Walk, WalkMerge, WalkState, WalkStep};
use lodestone_domain::{Id, TaskWay};

use crate::rows::{from_json, to_json};
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

impl Store {
    /// Keeps a new request with its steps.
    pub async fn add_walk(
        &self,
        project_id: &str,
        request: &str,
        steps: Vec<WalkStep>,
        merge: Option<WalkMerge>,
    ) -> StoreResult<Walk> {
        let mut walk = Self::new_walk(project_id, request, steps, merge);
        self.keep_walk(&mut walk).await?;
        Ok(walk)
    }

    /// A new request that is not kept yet.
    pub fn new_walk(
        project_id: &str,
        request: &str,
        steps: Vec<WalkStep>,
        merge: Option<WalkMerge>,
    ) -> Walk {
        let now = now_ms();
        Walk {
            id: new_id(),
            project_id: project_id.to_owned(),
            request: request.trim().to_owned(),
            state: WalkState::Stopped,
            steps,
            merge,
            way: TaskWay::Normal,
            branch: None,
            talk: Vec::new(),
            linked: Vec::new(),
            waits: false,
            thread: None,
            after: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Keeps how far a request is, and notes the time.
    pub async fn keep_walk(&self, walk: &mut Walk) -> StoreResult<()> {
        walk.updated_at = now_ms();
        let json = to_json("walks.walk", walk)?;
        sqlx::query!(
            "INSERT INTO walks (id, project_id, walk, created_at, updated_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET walk = excluded.walk, updated_at = excluded.updated_at",
            walk.id,
            walk.project_id,
            json,
            walk.created_at,
            walk.updated_at
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// One request.
    pub async fn get_walk(&self, id: &str) -> StoreResult<Walk> {
        let found = sqlx::query_scalar!("SELECT walk FROM walks WHERE id = ?", id)
            .fetch_optional(&self.pool)
            .await?;
        let json = found.ok_or_else(|| StoreError::not_found("request", id))?;
        from_json("walks.walk", &json)
    }

    /// The requests of a project, the newest first.
    pub async fn list_walks(&self, project_id: &str) -> StoreResult<Vec<Walk>> {
        let rows = sqlx::query_scalar!(
            "SELECT walk FROM walks WHERE project_id = ? ORDER BY created_at DESC, id DESC LIMIT 200",
            project_id
        );
        let rows = rows.fetch_all(&self.pool).await?;
        rows.iter()
            .map(|json| from_json("walks.walk", json))
            .collect()
    }

    /// Every message of one talk in its order. `first` is the id of the first one.
    pub async fn list_thread(&self, first: &str) -> StoreResult<Vec<Walk>> {
        let rows = sqlx::query_scalar!(
            "SELECT walk FROM walks WHERE id = ? OR thread = ? ORDER BY created_at, rowid",
            first,
            first
        );
        let rows = rows.fetch_all(&self.pool).await?;
        rows.iter()
            .map(|json| from_json("walks.walk", json))
            .collect()
    }

    /// The requests of all workspaces that go on only when the user does something, each with its workspace.
    pub async fn waiting_walks(&self) -> StoreResult<Vec<(Id, Walk)>> {
        let rows = sqlx::query!(
            "SELECT w.walk, p.workspace_id FROM walks w JOIN projects p ON p.id = w.project_id WHERE w.state = 'needs_you'"
        );
        let rows = rows.fetch_all(&self.pool).await?.into_iter();
        rows.map(|r| Ok((r.workspace_id, from_json("walks.walk", &r.walk)?)))
            .collect()
    }

    /// Forgets a request. What it did stays.
    pub async fn delete_walk(&self, id: &str) -> StoreResult<()> {
        sqlx::query!("DELETE FROM walks WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
