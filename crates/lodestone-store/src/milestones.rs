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
    /// The branch for its commits; the one for tasks without a plan when `None`.
    pub branch: Option<String>,
    /// Finished work comes into the user's folder. If not, the branch collects commits.
    pub in_folder: bool,
    /// Names its plan. The branch does without it.
    pub plan: Option<String>,
}

/// A plan whose tasks are all over and that made commits. All tasks of a project without a plan count as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverPlan {
    /// The project.
    pub project_id: String,
    /// The branch with its commits.
    pub branch: String,
    /// When the last of its tasks was over.
    pub since: i64,
    /// Its only task, when it is a request of its own without a plan.
    pub request_id: Option<String>,
}

/// The branch of tasks that belong to no plan.
pub const TASKS_BRANCH: &str = "lodestone/tasks";

pub(crate) struct MilestoneRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) title: String,
    pub(crate) goal: String,
    pub(crate) order: i64,
    pub(crate) branch: String,
    pub(crate) in_folder: bool,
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
            in_folder: r.in_folder,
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
    let branch = input.branch.as_deref().unwrap_or(TASKS_BRANCH);
    sqlx::query!(
        r#"INSERT INTO milestones (id, project_id, title, goal, "order", branch, in_folder, plan, status, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        id,
        input.project_id,
        input.title,
        input.goal,
        input.order,
        branch,
        input.in_folder,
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
    /// The branch that a task's commit goes to: the one of its plan.
    pub async fn branch_for_task(&self, task: &Task) -> StoreResult<String> {
        Ok(match &task.milestone_id {
            Some(id) => self.get_milestone(id).await?.branch,
            None => TASKS_BRANCH.to_owned(),
        })
    }

    /// The branch that a task works for, and whether its work comes into the user's folder there.
    pub async fn place_for_task(&self, task: &Task) -> StoreResult<(String, bool)> {
        Ok(match &task.milestone_id {
            Some(id) => {
                let milestone = self.get_milestone(id).await?;
                (milestone.branch, milestone.in_folder)
            }
            None => (TASKS_BRANCH.to_owned(), false),
        })
    }

    /// The plans of a workspace whose tasks are all over and that made commits, the one that is over longest first.
    pub async fn over_plans(&self, workspace_id: &str) -> StoreResult<Vec<OverPlan>> {
        let rows = sqlx::query_as!(
            OverPlan,
            r#"WITH over AS (
                 SELECT t.project_id, COALESCE(m.branch, ?2) AS branch,
                   CASE WHEN COUNT(*) = 1 AND MIN(t.way) <> 'plan' THEN MIN(t.id) END AS request_id
                 FROM projects p JOIN tasks t ON t.project_id = p.id
                 LEFT JOIN milestones m ON m.id = t.milestone_id
                 WHERE p.workspace_id = ?1 AND p.status <> 'archived' AND COALESCE(m.in_folder, 0) = 0
                 GROUP BY 1, 2
                 HAVING SUM(t.status NOT IN ('done', 'skipped')) = 0
                    AND SUM(t.status = 'done' AND t.commit_sha IS NOT NULL) > 0)
               SELECT o.project_id AS "project_id!: String", o.branch AS "branch!: String",
                 (SELECT COALESCE(MAX(e.created_at), 0) FROM tasks t
                  LEFT JOIN milestones m ON m.id = t.milestone_id
                  JOIN events e ON e.task_id = t.id AND e.kind = 'task.status_changed'
                  WHERE t.project_id = o.project_id AND COALESCE(m.branch, ?2) = o.branch) AS "since!: i64",
                 o.request_id AS "request_id?: String"
               FROM over o ORDER BY 3, 1, 2"#,
            workspace_id,
            TASKS_BRANCH
        );
        Ok(rows.fetch_all(&self.pool).await?)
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
            r#"SELECT id, project_id, title, goal, "order", branch, in_folder AS "in_folder: bool", plan, status, created_at, updated_at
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
            r#"SELECT id, project_id, title, goal, "order", branch, in_folder AS "in_folder: bool", plan, status, created_at, updated_at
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
    async fn a_plan_is_over_when_all_its_tasks_are_and_one_has_a_commit() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let mut plans = Vec::new();
        // The rates have two milestones.
        for branch in ["lodestone/rates", "lodestone/rates", "lodestone/texts"] {
            let new = NewMilestone {
                project_id: p.id.clone(),
                branch: Some(branch.into()),
                ..Default::default()
            };
            plans.push(store.create_milestone(&new).await.unwrap().id);
        }
        let add = async |id: &str, milestone: Option<&String>| {
            let new = NewTask {
                id: Some(id.into()),
                project_id: p.id.clone(),
                milestone_id: milestone.cloned(),
                title: id.into(),
                ..Default::default()
            };
            store.create_task(&new).await.unwrap();
        };
        let go = async |id: &str, steps: &[&str]| {
            for to in steps {
                let to = to.parse().unwrap();
                store.set_task_status(id, to, None).await.unwrap();
            }
        };
        let done = ["ready", "in_progress", "verifying", "done"];
        let over = async || {
            let found = store.over_plans(&p.workspace_id).await.unwrap();
            found.into_iter().map(|o| o.branch).collect::<Vec<_>>()
        };
        add("rate", Some(&plans[0])).await;
        add("round", Some(&plans[1])).await;
        add("text", Some(&plans[2])).await;
        go("rate", &done).await;
        store
            .set_task_result("rate", None, Some("abc"))
            .await
            .unwrap();
        assert!(over().await.is_empty());
        go("round", &["ready", "skipped"]).await;
        // Nothing of it was changed, so there is nothing to merge.
        go("text", &done).await;
        assert_eq!(over().await, ["lodestone/rates"]);
        let since = async || store.over_plans(&p.workspace_id).await.unwrap()[0].since;
        let before = since().await;
        store
            .set_task_result("rate", Some("Later."), Some("abc"))
            .await
            .unwrap();
        assert_eq!(since().await, before);

        add("alone", None).await;
        go("alone", &done).await;
        store
            .set_task_result("alone", None, Some("def"))
            .await
            .unwrap();
        assert_eq!(over().await, ["lodestone/rates", TASKS_BRANCH]);
        assert!(store.over_plans("else").await.unwrap().is_empty());

        // A request of its own is named, because it has no plan to look at.
        let way = lodestone_domain::TaskWay::Quick;
        let asked = store.add_request(&p.id, "Say hello", way).await.unwrap();
        go(&asked.id, &done).await;
        store
            .set_task_result(&asked.id, None, Some("fed"))
            .await
            .unwrap();
        let found = store.over_plans(&p.workspace_id).await.unwrap();
        let requests: Vec<_> = found.into_iter().filter_map(|o| o.request_id).collect();
        assert_eq!(requests, [asked.id]);
    }
}
