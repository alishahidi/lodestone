//! Runs that belong to a whole workspace. They count against its limits like those of its projects.

use lodestone_domain::{RunExitStatus, RunKind, Usage};

use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Input for a new run of a workspace.
#[derive(Debug, Clone)]
pub struct NewWorkspaceRun {
    /// The workspace.
    pub workspace_id: String,
    /// Kind of run.
    pub kind: RunKind,
    /// Model requested.
    pub model: String,
    /// Raw stream log path.
    pub log_path: Option<String>,
}

impl Store {
    /// Creates a run of a workspace that goes on now, and gives its id.
    pub async fn create_workspace_run(&self, input: &NewWorkspaceRun) -> StoreResult<String> {
        let (id, now, kind) = (new_id(), now_ms(), input.kind.as_str());
        sqlx::query!(
            "INSERT INTO workspace_runs (id, workspace_id, kind, model, started_at, log_path)
             VALUES (?, ?, ?, ?, ?, ?)",
            id,
            input.workspace_id,
            kind,
            input.model,
            now,
            input.log_path
        )
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Where the log of a run of a workspace is. `None` when it has none.
    pub async fn workspace_run_log(&self, id: &str) -> StoreResult<Option<String>> {
        let found = sqlx::query_scalar!("SELECT log_path FROM workspace_runs WHERE id = ?", id)
            .fetch_optional(&self.pool)
            .await?;
        found.ok_or_else(|| StoreError::not_found("run", id))
    }

    /// Overwrites the usage of a run of a workspace with the latest totals.
    pub async fn set_workspace_run_usage(&self, id: &str, usage: &Usage) -> StoreResult<()> {
        sqlx::query!(
            "UPDATE workspace_runs SET input_tokens = ?, output_tokens = ?, cache_read_tokens = ?,
                cache_write_tokens = ?, cost_usd = ? WHERE id = ?",
            usage.input_tokens,
            usage.output_tokens,
            usage.cache_read_tokens,
            usage.cache_write_tokens,
            usage.cost_usd,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Keeps which model answered, when it is another one than was asked for.
    pub async fn set_workspace_run_model(&self, id: &str, model: &str) -> StoreResult<()> {
        sqlx::query!(
            "UPDATE workspace_runs SET model = ? WHERE id = ?",
            model,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Marks a run of a workspace finished. It ends once: a second call is refused.
    pub async fn finish_workspace_run(
        &self,
        id: &str,
        status: RunExitStatus,
        error: Option<&str>,
    ) -> StoreResult<()> {
        let (now, status) = (now_ms(), status.as_str());
        let done = sqlx::query!(
            "UPDATE workspace_runs SET exit_status = ?, error = ?, ended_at = ?
             WHERE id = ? AND exit_status = 'running'",
            status,
            error,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::Invalid("This run has already ended.".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn a_run_of_a_workspace_counts_for_it_and_for_the_day() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let ws = project.workspace_id.clone();
        let other = store.create_workspace("Other", "").await.unwrap().id;
        let new = NewWorkspaceRun {
            workspace_id: ws.clone(),
            kind: RunKind::Propose,
            model: "sonnet".into(),
            log_path: None,
        };
        let id = store.create_workspace_run(&new).await.unwrap();
        assert_eq!(store.workspace_run_log(&id).await.unwrap(), None);
        assert!(store.workspace_run_log("gone").await.is_err());
        let usage = Usage {
            input_tokens: 50,
            output_tokens: 30,
            cache_read_tokens: 1_000,
            cache_write_tokens: 20,
            cost_usd: 0.5,
        };
        store.set_workspace_run_usage(&id, &usage).await.unwrap();
        // 100, and a tenth of 1,000.
        assert_eq!(store.used_since(0).await.unwrap(), 200);
        let used = store.used_in_workspace(&ws, 0, 0).await.unwrap();
        assert_eq!(
            (used.today, used.workspace, used.project, used.task),
            (200, 200, 0, 0)
        );
        let used = store.used_in_workspace(&other, 0, 0).await.unwrap();
        assert_eq!((used.today, used.workspace), (200, 0));
        let used = store.used(&project.id, None, 0, 0).await.unwrap();
        assert_eq!((used.workspace, used.project), (200, 0));

        store
            .finish_workspace_run(&id, RunExitStatus::Success, None)
            .await
            .unwrap();
        let twice = store.finish_workspace_run(&id, RunExitStatus::Failed, None);
        assert!(matches!(twice.await, Err(StoreError::Invalid(_))));

        // One that Lodestone left behind is found with the others.
        store.create_workspace_run(&new).await.unwrap();
        store.mark_interrupted_runs().await.unwrap();
        let left = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM workspace_runs WHERE exit_status = 'running'",
        );
        assert_eq!(left.fetch_one(&store.pool).await.unwrap(), 0);

        // It was spent, whatever happens to the workspace.
        store.delete_workspace(&ws).await.unwrap();
        assert_eq!(store.used_since(0).await.unwrap(), 200);
    }
}
