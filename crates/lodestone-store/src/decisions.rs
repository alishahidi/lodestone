//! Decision repository.

use lodestone_domain::{Decision, DecisionAuthor};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

struct DecisionRow {
    id: String,
    project_id: String,
    task_id: Option<String>,
    title: String,
    rationale: String,
    created_by: String,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<DecisionRow> for Decision {
    type Error = StoreError;

    fn try_from(r: DecisionRow) -> StoreResult<Self> {
        Ok(Decision {
            id: r.id,
            project_id: r.project_id,
            task_id: r.task_id,
            title: r.title,
            rationale: r.rationale,
            created_by: parse(&r.created_by)?,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

impl Store {
    /// Records a decision.
    pub async fn add_decision(
        &self,
        project_id: &str,
        task_id: Option<&str>,
        title: &str,
        rationale: &str,
        created_by: DecisionAuthor,
    ) -> StoreResult<Decision> {
        let mut tx = self.begin_write().await?;
        let new = insert_decision(&mut tx, project_id, task_id, title, rationale, created_by);
        let decision = new.await?;
        tx.commit().await?;
        Ok(decision)
    }

    /// Decisions of a project, oldest first.
    pub async fn list_decisions(&self, project_id: &str) -> StoreResult<Vec<Decision>> {
        let rows = sqlx::query_as!(
            DecisionRow,
            "SELECT id, project_id, task_id, title, rationale, created_by, created_at, updated_at
             FROM decisions WHERE project_id = ? ORDER BY created_at, rowid",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Decision::try_from).collect()
    }

    /// Decisions made in one task.
    pub async fn list_task_decisions(&self, task_id: &str) -> StoreResult<Vec<Decision>> {
        let rows = sqlx::query_as!(
            DecisionRow,
            "SELECT id, project_id, task_id, title, rationale, created_by, created_at, updated_at
             FROM decisions WHERE task_id = ? ORDER BY created_at, rowid",
            task_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Decision::try_from).collect()
    }
}

/// See [`Store::add_decision`].
pub(crate) async fn insert_decision(
    tx: &mut SqliteConnection,
    project_id: &str,
    task_id: Option<&str>,
    title: &str,
    rationale: &str,
    created_by: DecisionAuthor,
) -> StoreResult<Decision> {
    let id = new_id();
    let now = now_ms();
    let by = created_by.as_str();
    sqlx::query!(
            "INSERT INTO decisions (id, project_id, task_id, title, rationale, created_by, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            id,
            project_id,
            task_id,
            title,
            rationale,
            by,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
    insert_event(
        tx,
        &NewEvent::new(
            event_kinds::DECISION_LOGGED,
            Some(project_id),
            task_id,
            json!({ "decision_id": id, "title": title, "by": created_by }),
        ),
    )
    .await?;
    Ok(Decision {
        id,
        project_id: project_id.to_owned(),
        task_id: task_id.map(str::to_owned),
        title: title.to_owned(),
        rationale: rationale.to_owned(),
        created_by,
        created_at: now,
        updated_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn add_and_list() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store
            .add_decision(
                &p.id,
                None,
                "Use SQLite",
                "local only",
                DecisionAuthor::Planner,
            )
            .await
            .unwrap();
        let all = store.list_decisions(&p.id).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].created_by, DecisionAuthor::Planner);
        assert!(store.list_task_decisions("t").await.unwrap().is_empty());
    }
}
