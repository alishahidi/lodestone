//! What came of checking the projects of a change set together.

use lodestone_domain::changes::together::{Commits, Together};
use lodestone_domain::{Id, TaskStatus};

use crate::rows::{from_json, parse, to_json};
use crate::{Store, StoreResult};

impl Store {
    /// Keeps the last check of all projects together.
    pub async fn save_together(&self, change_id: &str, report: &Together) -> StoreResult<()> {
        let report = to_json("change_checks.report", report)?;
        sqlx::query!(
            "INSERT INTO change_checks (change_set_id, report) VALUES (?, ?)
             ON CONFLICT (change_set_id) DO UPDATE SET report = excluded.report",
            change_id,
            report
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The last check of all projects together. `None` before the first one.
    pub async fn get_together(&self, change_id: &str) -> StoreResult<Option<Together>> {
        let found = sqlx::query_scalar!(
            "SELECT report FROM change_checks WHERE change_set_id = ?",
            change_id
        );
        let found = found.fetch_optional(&self.pool).await?;
        found
            .map(|text| from_json("change_checks.report", &text))
            .transpose()
    }

    /// The change set that a task belongs to, if any.
    pub async fn change_of_task(&self, task_id: &str) -> StoreResult<Option<Id>> {
        let found = sqlx::query_scalar!(
            "SELECT change_set_id FROM change_set_parts WHERE task_id = ?",
            task_id
        );
        Ok(found.fetch_optional(&self.pool).await?)
    }

    /// The approved change sets in which a project has a task.
    pub async fn changes_with(&self, project_id: &str) -> StoreResult<Vec<Id>> {
        let found = sqlx::query_scalar!(
            "SELECT change_set_id FROM change_set_parts WHERE project_id = ? AND task_id IS NOT NULL ORDER BY change_set_id",
            project_id
        );
        Ok(found.fetch_all(&self.pool).await?)
    }

    /// Which change of each project counts now, in the order of the change set. A project whose task was deleted is left out.
    pub async fn change_commits(&self, change_id: &str) -> StoreResult<Commits> {
        let rows = sqlx::query!(
            "SELECT p.project_id, t.status, t.commit_sha FROM change_set_parts p
             JOIN tasks t ON t.id = p.task_id WHERE p.change_set_id = ? ORDER BY p.position",
            change_id
        );
        let rows = rows.fetch_all(&self.pool).await?;
        rows.into_iter()
            .map(|r| {
                let status: TaskStatus = parse(&r.status)?;
                let commit = r.commit_sha.filter(|_| status == TaskStatus::Done);
                Ok((r.project_id, commit))
            })
            .collect()
    }
}
