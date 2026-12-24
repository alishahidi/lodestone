//! Milestone repository.

use lodestone_domain::{Milestone, MilestoneStatus, Task};

use sqlx::SqliteConnection;

use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Input for a new milestone.
#[derive(Debug, Clone, Default)]
pub struct NewMilestone {
    /// Id to use; generated when `None`.
    pub id: Option<String>,
    /// Owning project.
    pub project_id: String,
    /// Title.
    pub title: String,
    /// Goal.
    pub goal: String,
    /// Position.
    pub order: i64,
    /// The branch its work is for; the one that is checked out when it begins when `None`.
    pub branch: Option<String>,
    /// Names its plan. The branch does without it.
    pub plan: Option<String>,
}

pub(crate) struct MilestoneRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) title: String,
    pub(crate) goal: String,
    pub(crate) order: i64,
    pub(crate) branch: String,
    pub(crate) plan: Option<String>,
    pub(crate) status: String,
    pub(crate) created_at: i64,
    pub(crate) updated_at: i64,
}

impl TryFrom<MilestoneRow> for Milestone {
    type Error = StoreError;

    fn try_from(r: MilestoneRow) -> StoreResult<Self> {
        Ok(Milestone {
            id: r.id,
            project_id: r.project_id,
            title: r.title,
            goal: r.goal,
            order: r.order,
            branch: r.branch,
            plan: r.plan,
            status: parse(&r.status)?,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

/// The place behind every milestone that a project has.
pub(crate) async fn next_order(conn: &mut SqliteConnection, project_id: &str) -> StoreResult<i64> {
    let next = sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX("order") + 1, 0) AS "next!: i64" FROM milestones WHERE project_id = ?"#,
        project_id
    );
    Ok(next.fetch_one(conn).await?)
}

/// Inserts a milestone made at `now`, on an existing connection or transaction. Gives its id.
pub(crate) async fn insert_milestone(
    conn: &mut SqliteConnection,
    input: &NewMilestone,
    now: i64,
) -> StoreResult<String> {
    let id = input.id.clone().unwrap_or_else(new_id);
    let status = MilestoneStatus::Todo.as_str();
    let branch = input.branch.as_deref().unwrap_or_default();
    sqlx::query!(
        r#"INSERT INTO milestones (id, project_id, title, goal, "order", branch, plan, status, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        id,
        input.project_id,
        input.title,
        input.goal,
        input.order,
        branch,
        input.plan,
        status,
        now,
        now
    )
    .execute(conn)
    .await?;
    Ok(id)
}

impl Store {
    /// The branch that a task works for. Empty when it begins on the one that is checked out then.
    pub async fn branch_for_task(&self, task: &Task) -> StoreResult<String> {
        Ok(match &task.milestone_id {
            Some(id) => self.get_milestone(id).await?.branch,
            None => String::new(),
        })
    }

    /// Notes the branch that the work of a plan has begun on, when it had none. The rest of the plan is for it too.
    pub async fn note_work_begins_on(&self, milestone_id: &str, branch: &str) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE milestones SET branch = ?1, updated_at = ?2
             WHERE branch = '' AND (id = ?3 OR (project_id, plan) = (SELECT project_id, plan FROM milestones WHERE id = ?3))",
            branch,
            now,
            milestone_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Notes that work is for another branch now, with the rest of its plan that was for the same one.
    pub async fn move_plan(&self, milestone_id: &str, branch: &str) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE milestones SET branch = ?1, updated_at = ?2
             WHERE id = ?3 OR (project_id, plan, branch) = (SELECT project_id, plan, branch FROM milestones WHERE id = ?3)",
            branch,
            now,
            milestone_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Creates a milestone.
    pub async fn create_milestone(&self, input: &NewMilestone) -> StoreResult<Milestone> {
        let mut conn = self.pool.acquire().await?;
        let id = insert_milestone(&mut conn, input, now_ms()).await?;
        drop(conn);
        self.get_milestone(&id).await
    }

    /// Loads one milestone.
    pub async fn get_milestone(&self, id: &str) -> StoreResult<Milestone> {
        let row = sqlx::query_as!(
            MilestoneRow,
            r#"SELECT id, project_id, title, goal, "order", branch, plan, status, created_at, updated_at
               FROM milestones WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("milestone", id))?;
        row.try_into()
    }

    /// Milestones of a project in order.
    pub async fn list_milestones(&self, project_id: &str) -> StoreResult<Vec<Milestone>> {
        let rows = sqlx::query_as!(
            MilestoneRow,
            r#"SELECT id, project_id, title, goal, "order", branch, plan, status, created_at, updated_at
               FROM milestones WHERE project_id = ? ORDER BY "order", id"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Milestone::try_from).collect()
    }

    /// Edits title and goal.
    pub async fn update_milestone(
        &self,
        id: &str,
        title: &str,
        goal: &str,
    ) -> StoreResult<Milestone> {
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE milestones SET title = ?, goal = ?, updated_at = ? WHERE id = ?",
            title,
            goal,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("milestone", id));
        }
        self.get_milestone(id).await
    }

    /// Sets a milestone's status.
    pub async fn set_milestone_status(&self, id: &str, status: MilestoneStatus) -> StoreResult<()> {
        let now = now_ms();
        let s = status.as_str();
        sqlx::query!(
            "UPDATE milestones SET status = ?, updated_at = ? WHERE id = ?",
            s,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Deletes every milestone and task of a project (re-planning).
    pub async fn clear_plan(&self, project_id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!("DELETE FROM tasks WHERE project_id = ?", project_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM milestones WHERE project_id = ?", project_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::NewTask;

    #[tokio::test]
    async fn crud_and_clear() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let m2 = store
            .create_milestone(&NewMilestone {
                project_id: p.id.clone(),
                title: "Later".into(),
                order: 2,
                ..Default::default()
            })
            .await
            .unwrap();
        store
            .create_milestone(&NewMilestone {
                project_id: p.id.clone(),
                title: "First".into(),
                order: 1,
                ..Default::default()
            })
            .await
            .unwrap();
        let titles: Vec<_> = store
            .list_milestones(&p.id)
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.title)
            .collect();
        assert_eq!(titles, ["First", "Later"]);

        store
            .set_milestone_status(&m2.id, MilestoneStatus::Done)
            .await
            .unwrap();
        let m = store
            .update_milestone(&m2.id, "Last", "ship")
            .await
            .unwrap();
        assert_eq!(
            (m.title.as_str(), m.status),
            ("Last", MilestoneStatus::Done)
        );

        store
            .create_task(&NewTask {
                project_id: p.id.clone(),
                milestone_id: Some(m2.id.clone()),
                title: "t".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        store.clear_plan(&p.id).await.unwrap();
        assert!(store.list_milestones(&p.id).await.unwrap().is_empty());
        assert!(store.list_tasks(&p.id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_plan_without_a_branch_gets_the_one_it_begins_on() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let mut made = Vec::new();
        for (plan, branch) in [("a", None), ("a", None), ("b", None), ("a", Some("main"))] {
            let new = NewMilestone {
                project_id: p.id.clone(),
                plan: Some(plan.into()),
                branch: branch.map(str::to_owned),
                ..Default::default()
            };
            made.push(store.create_milestone(&new).await.unwrap().id);
        }
        store
            .note_work_begins_on(&made[0], "feat/rates")
            .await
            .unwrap();
        // It stays where it began.
        store.note_work_begins_on(&made[1], "other").await.unwrap();
        let mut found = Vec::new();
        for id in &made {
            found.push(store.get_milestone(id).await.unwrap().branch);
        }
        assert_eq!(found, ["feat/rates", "feat/rates", "", "main"]);
        store.move_plan(&made[1], "feat/moved").await.unwrap();
        let mut found = Vec::new();
        for id in &made {
            found.push(store.get_milestone(id).await.unwrap().branch);
        }
        assert_eq!(found, ["feat/moved", "feat/moved", "", "main"]);
    }
}
