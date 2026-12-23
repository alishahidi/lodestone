//! Which tasks a project works on when not all of them were asked for, and what it waits for in other projects.

use lodestone_domain::{ChangeSet, ChangeSetState, Id, ProjectStatus};

use crate::change_sets::read_change_set;
use crate::rows::parse;
use crate::{now_ms, Store, StoreError, StoreResult};

/// A task of another project that must be done first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeededElsewhere {
    /// The task that waits.
    pub task_id: Id,
    /// The key of the one that it waits for.
    pub key: String,
    /// The name of its project.
    pub project: String,
}

impl Store {
    /// Notes that the user wants the tasks of an approved change set done now. A project that does nothing at the moment
    /// works only on its part. One that works on everything goes on with that.
    pub async fn start_change_set(&self, id: &str) -> StoreResult<ChangeSet> {
        let mut tx = self.begin_write().await?;
        let change = read_change_set(&mut tx, id).await?;
        if change.state != ChangeSetState::Approved {
            let why = "Approve the plan of this change set first.";
            return Err(StoreError::Invalid(why.into()));
        }
        let now = now_ms();
        sqlx::query!(
            "UPDATE change_sets SET started_at = COALESCE(started_at, ?) WHERE id = ?",
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        let open = change.parts.iter().filter_map(|p| p.task.as_ref());
        for task in open.filter(|t| !t.status.is_terminal()) {
            sqlx::query!("DELETE FROM held_tasks WHERE task_id = ?", task.id)
                .execute(&mut *tx)
                .await?;
            let status =
                sqlx::query_scalar!("SELECT status FROM projects WHERE id = ?", task.project_id);
            let status: ProjectStatus = parse(&status.fetch_one(&mut *tx).await?)?;
            let chosen = sqlx::query_scalar!(
                "SELECT COUNT(*) FROM chosen_tasks WHERE project_id = ?",
                task.project_id
            );
            let has_chosen = chosen.fetch_one(&mut *tx).await? > 0;
            if status == ProjectStatus::Running && !has_chosen {
                continue;
            }
            sqlx::query!(
                "INSERT OR IGNORE INTO chosen_tasks (task_id, project_id) VALUES (?, ?)",
                task.id,
                task.project_id
            )
            .execute(&mut *tx)
            .await?;
        }
        let change = read_change_set(&mut tx, id).await?;
        tx.commit().await?;
        Ok(change)
    }

    /// The only tasks that a project works on. When there are none, it works on all. While it holds one back, these are
    /// all others.
    pub async fn chosen_tasks(&self, project_id: &str) -> StoreResult<Vec<Id>> {
        let ids = sqlx::query_scalar!(
            r#"SELECT task_id AS "id!: String" FROM chosen_tasks WHERE project_id = ?1
               UNION
               SELECT id FROM tasks WHERE project_id = ?1
                 AND NOT EXISTS (SELECT 1 FROM chosen_tasks WHERE project_id = ?1)
                 AND EXISTS (SELECT 1 FROM held_tasks WHERE project_id = ?1)
                 AND id NOT IN (SELECT task_id FROM held_tasks)
               ORDER BY 1"#,
            project_id
        );
        Ok(ids.fetch_all(&self.pool).await?)
    }

    /// The project works on this task too, when it works only on some. Otherwise it does already.
    pub async fn also_choose(&self, task_id: &str) -> StoreResult<()> {
        sqlx::query!("DELETE FROM held_tasks WHERE task_id = ?", task_id)
            .execute(&self.pool)
            .await?;
        sqlx::query!(
            "INSERT OR IGNORE INTO chosen_tasks (task_id, project_id)
             SELECT id, project_id FROM tasks
             WHERE id = ? AND project_id IN (SELECT project_id FROM chosen_tasks)",
            task_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The project works on all its tasks again.
    pub async fn choose_all(&self, project_id: &str) -> StoreResult<()> {
        sqlx::query!("DELETE FROM chosen_tasks WHERE project_id = ?", project_id)
            .execute(&self.pool)
            .await?;
        sqlx::query!("DELETE FROM held_tasks WHERE project_id = ?", project_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// What the open tasks of a project wait for in other projects, as far as it belongs to a change set that was
    /// started. Only then somebody works on it, or will.
    pub async fn needed_elsewhere(&self, project_id: &str) -> StoreResult<Vec<NeededElsewhere>> {
        let needed = sqlx::query_as!(
            NeededElsewhere,
            r#"SELECT DISTINCT t.id AS "task_id!: String", k.task_key AS "key!: String", o.name AS "project!: String"
               FROM tasks t
               JOIN task_dependencies d ON d.task_id = t.id
               JOIN tasks n ON n.id = d.depends_on_id AND n.project_id <> t.project_id
               JOIN projects o ON o.id = n.project_id
               JOIN task_keys k ON k.task_id = n.id
               JOIN change_set_parts own ON own.task_id = t.id
               JOIN change_set_parts other ON other.task_id = n.id AND other.change_set_id = own.change_set_id
               JOIN change_sets c ON c.id = own.change_set_id AND c.started_at IS NOT NULL
               WHERE t.project_id = ? AND t.status NOT IN ('done', 'skipped') AND n.status NOT IN ('done', 'skipped')
               ORDER BY o.name, k.task_key"#,
            project_id
        );
        Ok(needed.fetch_all(&self.pool).await?)
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{ProjectStatus, TaskStatus};

    use crate::change_sets::testing::Three;
    use crate::StoreError;

    #[tokio::test]
    async fn a_started_change_set_chooses_its_tasks() {
        let t = Three::new().await;
        let store = &t.s.store;
        let own = t.s.task(&t.lib, "Something else").await;
        let running = ProjectStatus::Running;
        store
            .set_project_status(&t.s.web, running, None)
            .await
            .unwrap();
        let planned = t.planned().await;
        let early = store.start_change_set(&planned.id).await;
        assert!(matches!(early, Err(StoreError::Invalid(why)) if why.contains("Approve")));
        let change = store
            .approve_change_set(&planned.id, planned.version)
            .await
            .unwrap();
        assert_eq!(change.started_at, None);
        assert!(store.needed_elsewhere(&t.s.web).await.unwrap().is_empty());

        let change = store.start_change_set(&change.id).await.unwrap();
        assert!(change.started_at.is_some());
        let task = |id: &str| {
            let part = change.parts.iter().find(|p| p.project_id == id);
            part.unwrap().task.clone().unwrap()
        };
        let lib = task(&t.lib);
        assert_eq!(
            store.chosen_tasks(&t.lib).await.unwrap(),
            std::slice::from_ref(&lib.id)
        );
        // It works on everything already, and goes on with that.
        assert!(store.chosen_tasks(&t.s.web).await.unwrap().is_empty());

        let needed = store.needed_elsewhere(&t.s.web).await.unwrap();
        assert_eq!(needed.len(), 1);
        assert_eq!(
            (needed[0].key.as_str(), needed[0].project.as_str()),
            (lib.key.as_str(), "shared-lib")
        );
        assert_eq!(needed[0].task_id, task(&t.s.web).id);
        assert!(store.needed_elsewhere(&t.lib).await.unwrap().is_empty());

        // The user wants another one of the same project too.
        store.also_choose(&own).await.unwrap();
        assert_eq!(store.chosen_tasks(&t.lib).await.unwrap().len(), 2);
        store.also_choose(&task(&t.s.web).id).await.unwrap();
        assert!(store.chosen_tasks(&t.s.web).await.unwrap().is_empty());
        store.choose_all(&t.lib).await.unwrap();
        assert!(store.chosen_tasks(&t.lib).await.unwrap().is_empty());

        store
            .set_task_status(&lib.id, TaskStatus::Skipped, None)
            .await
            .unwrap();
        assert!(store.needed_elsewhere(&t.s.web).await.unwrap().is_empty());
        // A project at work on everything leaves the task of a new change set alone, and not its own new ones.
        let held = t.planned().await;
        let held = store.approve_change_set(&held.id, held.version).await;
        let held = held.unwrap();
        let of_web = held.parts.iter().find(|p| p.project_id == t.s.web);
        let of_web = of_web.unwrap().task.as_ref().unwrap().id.clone();
        let new = t.s.task(&t.s.web, "New").await;
        let chosen = store.chosen_tasks(&t.s.web).await.unwrap();
        assert!(chosen.contains(&new) && !chosen.contains(&of_web));
        store.start_change_set(&held.id).await.unwrap();
        assert!(store.chosen_tasks(&t.s.web).await.unwrap().is_empty());
        store.choose_all(&t.lib).await.unwrap();
        // Started again, only what is left is chosen.
        let again = store.start_change_set(&change.id).await.unwrap();
        assert_eq!(again.started_at, change.started_at);
        assert!(store.chosen_tasks(&t.lib).await.unwrap().is_empty());
        assert_eq!(store.chosen_tasks(&t.s.billing).await.unwrap().len(), 2);
    }
}
