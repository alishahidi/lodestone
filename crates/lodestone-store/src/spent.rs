//! What runs used, as budgets count it. The view `spent` weighs cache reads, and still knows what the
//! runs of deleted projects used. A run counts for the day it started.

use sqlx::SqliteConnection;

use crate::{Store, StoreResult};

/// Tokens used at each level that can have a limit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Used {
    /// Everything on this computer since the day began.
    pub today: i64,
    /// The workspace since the month began.
    pub workspace: i64,
    /// The project since the month began.
    pub project: i64,
    /// The task, in all its runs.
    pub task: i64,
}

/// What one run used.
#[derive(Debug, Clone, PartialEq)]
pub struct SpentRun {
    /// When it started.
    pub at: i64,
    /// Its project. `None` when that was deleted.
    pub project_id: Option<String>,
    /// The model that was asked for.
    pub model: String,
    /// Tokens as budgets count them.
    pub tokens: i64,
    /// Tokens read from the cache.
    pub cache_read_tokens: i64,
    /// How many of `tokens` stand for them.
    pub cache_read_counted: i64,
    /// Cost, as Claude Code reports it.
    pub cost_usd: f64,
}

/// Keeps what the runs of a project, or of a whole workspace, used, before they are deleted.
pub(crate) async fn keep_usage(
    conn: &mut SqliteConnection,
    workspace_id: Option<&str>,
    project_id: Option<&str>,
) -> StoreResult<()> {
    sqlx::query!(
        "INSERT INTO deleted_usage
            (at, workspace_id, model, tokens, cache_read_tokens, cache_read_counted, cost_usd)
         SELECT at, workspace_id, model, uncached_tokens + cache_read_counted, cache_read_tokens,
            cache_read_counted, cost_usd
         FROM run_usage WHERE workspace_id = ? OR project_id = ?",
        workspace_id,
        project_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

impl Store {
    /// What counts against the limits of a project, and of one of its tasks. `day` and `month` are
    /// when these began.
    pub async fn used(
        &self,
        project_id: &str,
        task_id: Option<&str>,
        day: i64,
        month: i64,
    ) -> StoreResult<Used> {
        // No run of a task is older than the task, so only the newest runs are read.
        let row = sqlx::query_as!(
            Used,
            r#"SELECT
                COALESCE(SUM(CASE WHEN at >= ?1 THEN tokens END), 0) AS "today!: i64",
                COALESCE(SUM(CASE WHEN at >= ?2 AND workspace_id =
                    (SELECT workspace_id FROM projects WHERE id = ?3) THEN tokens END), 0) AS "workspace!: i64",
                COALESCE(SUM(CASE WHEN at >= ?2 AND project_id = ?3 THEN tokens END), 0) AS "project!: i64",
                COALESCE(SUM(CASE WHEN task_id = ?4 THEN tokens END), 0) AS "task!: i64"
               FROM spent
               WHERE at >= MIN(?2, COALESCE((SELECT created_at FROM tasks WHERE id = ?4), ?2))"#,
            day,
            month,
            project_id,
            task_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(row)
    }

    /// What counts against the limits of a workspace as a whole. `day` and `month` as in [`Store::used`].
    pub async fn used_in_workspace(
        &self,
        workspace_id: &str,
        day: i64,
        month: i64,
    ) -> StoreResult<Used> {
        let row = sqlx::query!(
            r#"SELECT
                COALESCE(SUM(CASE WHEN at >= ?1 THEN tokens END), 0) AS "today!: i64",
                COALESCE(SUM(CASE WHEN at >= ?2 AND workspace_id = ?3 THEN tokens END), 0)
                    AS "workspace!: i64"
               FROM spent WHERE at >= MIN(?1, ?2)"#,
            day,
            month,
            workspace_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(Used {
            today: row.today,
            workspace: row.workspace,
            ..Used::default()
        })
    }

    /// What was used on this computer since `since`.
    pub async fn used_since(&self, since: i64) -> StoreResult<i64> {
        let sum = sqlx::query_scalar!(
            r#"SELECT COALESCE(SUM(tokens), 0) AS "tokens!: i64" FROM spent WHERE at >= ?"#,
            since
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(sum)
    }

    /// What each run in a workspace used since `since`, oldest first.
    pub async fn spent_runs(&self, workspace_id: &str, since: i64) -> StoreResult<Vec<SpentRun>> {
        let rows = sqlx::query_as!(
            SpentRun,
            r#"SELECT at AS "at!: i64", project_id AS "project_id: String", model AS "model!: String",
                tokens AS "tokens!: i64", cache_read_tokens AS "cache_read_tokens!: i64",
                cache_read_counted AS "cache_read_counted!: i64", cost_usd AS "cost_usd!: f64"
               FROM spent WHERE at >= ? AND workspace_id = ? ORDER BY at"#,
            since,
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Tokens and cost of a workspace that belong to none of its projects, from `from` until just before `until`: its
    /// Inbox, its workspace tasks, and projects that were deleted.
    pub async fn spent_without_project(
        &self,
        workspace_id: &str,
        from: i64,
        until: i64,
    ) -> StoreResult<(i64, f64)> {
        let row = sqlx::query!(
            r#"SELECT COALESCE(SUM(tokens), 0) AS "tokens!: i64", COALESCE(SUM(cost_usd), 0.0) AS "cost_usd!: f64"
               FROM spent WHERE at >= ? AND at < ? AND workspace_id = ? AND project_id IS NULL"#,
            from,
            until,
            workspace_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((row.tokens, row.cost_usd))
    }

    /// What each task of a project used in all its runs, the most first. Tasks without runs are
    /// left out.
    pub async fn tokens_by_task(&self, project_id: &str) -> StoreResult<Vec<(String, i64)>> {
        let rows = sqlx::query!(
            r#"SELECT task_id AS "task_id!: String", SUM(tokens) AS "tokens!: i64"
               FROM spent WHERE project_id = ? AND task_id IS NOT NULL
               GROUP BY task_id ORDER BY 2 DESC, 1"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.task_id, r.tokens)).collect())
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{Project, ProjectSettings, RunKind, Usage};

    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::{NewProject, NewRun, NewTask};

    async fn project_in(store: &Store, workspace_id: &str, name: &str) -> Project {
        let new = NewProject {
            workspace_id: workspace_id.into(),
            name: name.into(),
            root_path: format!("/tmp/{name}"),
            stack_hint: String::new(),
            settings: ProjectSettings::default(),
        };
        store.create_project(&new).await.unwrap()
    }

    /// A run that started at `at`, and used 100 tokens and 1,000 from the cache.
    async fn run(store: &Store, project: &Project, task_id: Option<&str>, at: i64) {
        let new = NewRun {
            project_id: project.id.clone(),
            task_id: task_id.map(Into::into),
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let id = store.create_run(&new).await.unwrap().id;
        let usage = Usage {
            input_tokens: 50,
            output_tokens: 30,
            cache_read_tokens: 1000,
            cache_write_tokens: 20,
            cost_usd: 0.5,
        };
        store.set_run_usage(&id, &usage).await.unwrap();
        sqlx::query("UPDATE runs SET started_at = ? WHERE id = ?")
            .bind(at)
            .bind(id)
            .execute(&store.pool)
            .await
            .unwrap();
    }

    async fn task(store: &Store, project: &Project, created_at: i64) -> String {
        let new = NewTask {
            project_id: project.id.clone(),
            title: "Add a rate".into(),
            ..Default::default()
        };
        let id = store.create_task(&new).await.unwrap().id;
        sqlx::query("UPDATE tasks SET created_at = ? WHERE id = ?")
            .bind(created_at)
            .bind(&id)
            .execute(&store.pool)
            .await
            .unwrap();
        id
    }

    #[tokio::test]
    async fn each_level_counts_its_own_runs() {
        let (store, _dir) = temp_store().await;
        let ours = seed_project(&store).await;
        let sibling = project_in(&store, &ours.workspace_id, "web").await;
        let other = store.create_workspace("Other", "").await.unwrap();
        let elsewhere = project_in(&store, &other.id, "elsewhere").await;
        // The month began at 100, the day at 200, and the task is older than both.
        let id = task(&store, &ours, 10).await;
        run(&store, &ours, Some(&id), 50).await;
        run(&store, &ours, Some(&id), 100).await;
        run(&store, &ours, None, 199).await;
        run(&store, &sibling, None, 150).await;
        run(&store, &ours, None, 200).await;
        run(&store, &elsewhere, None, 250).await;

        // 100, and a tenth of 1,000.
        let each = 200;
        let used = store.used(&ours.id, Some(&id), 200, 100).await.unwrap();
        let expected = Used {
            today: 2 * each,
            workspace: 4 * each,
            project: 3 * each,
            task: 2 * each,
        };
        assert_eq!(used, expected);
        let without = store.used(&ours.id, None, 200, 100).await.unwrap();
        assert_eq!(
            without,
            Used {
                task: 0,
                ..expected
            }
        );
        assert_eq!(store.used_since(200).await.unwrap(), 2 * each);
        assert_eq!(store.used_since(251).await.unwrap(), 0);
        let by_task = store.tokens_by_task(&ours.id).await.unwrap();
        assert_eq!(by_task, [(id, 2 * each)]);
    }

    #[tokio::test]
    async fn cache_reads_weigh_what_the_project_says() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        run(&store, &p, None, 5).await;
        for (weight, counted) in [(0.0, 0), (0.0015, 2), (1.0, 1000)] {
            let settings = ProjectSettings {
                cache_read_weight: weight,
                ..Default::default()
            };
            let set = store.update_project_settings(&p.id, &settings);
            set.await.unwrap();
            let runs = store.spent_runs(&p.workspace_id, 0).await.unwrap();
            let found = (runs[0].tokens, runs[0].cache_read_counted);
            assert_eq!(found, (100 + counted, counted));
            // The same as everywhere else in Lodestone.
            let usage = store.usage_for_project(&p.id).await.unwrap();
            assert_eq!(usage.weighted_tokens(weight), found.0);
        }
    }

    #[tokio::test]
    async fn what_was_used_stays_used_after_a_delete() {
        let (store, _dir) = temp_store().await;
        let first = seed_project(&store).await;
        let other = store.create_workspace("Other", "").await.unwrap();
        let second = project_in(&store, &other.id, "second").await;
        run(&store, &first, None, 10).await;
        run(&store, &second, None, 20).await;
        run(&store, &second, None, 30).await;

        store.delete_project(&first.id).await.unwrap();
        assert_eq!(store.used_since(0).await.unwrap(), 600);
        let kept = store.spent_runs(&first.workspace_id, 0).await.unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].at, kept[0].tokens), (10, 200));
        assert_eq!((kept[0].project_id.as_ref(), kept[0].cost_usd), (None, 0.5));
        let gone = |from, until| store.spent_without_project(&first.workspace_id, from, until);
        assert_eq!(gone(10, 11).await.unwrap(), (200, 0.5));
        assert_eq!(gone(0, 10).await.unwrap(), (0, 0.0));
        assert_eq!(gone(11, 99).await.unwrap(), (0, 0.0));

        store.delete_workspace(&second.workspace_id).await.unwrap();
        assert_eq!(store.used_since(0).await.unwrap(), 600);
        assert_eq!(store.used_since(25).await.unwrap(), 200);
    }
}
