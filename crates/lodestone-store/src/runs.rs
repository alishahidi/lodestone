//! Run repository and usage aggregation.

use lodestone_domain::packet::Packet;
use lodestone_domain::verify::Report;
use lodestone_domain::{Run, RunExitStatus, RunKind, TaskTimes, Usage};
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Why a run that was found at the start has no end.
const STOPPED: &str = "Lodestone stopped while this run was active.";

/// Input for a new run.
#[derive(Debug, Clone)]
pub struct NewRun {
    /// Owning project.
    pub project_id: String,
    /// Task, for task runs.
    pub task_id: Option<String>,
    /// Kind of run.
    pub kind: RunKind,
    /// Model requested.
    pub model: String,
    /// Raw stream log path.
    pub log_path: Option<String>,
    /// What the session is told, when that is worth keeping.
    pub packet: Option<Packet>,
}

struct RunRow {
    id: String,
    project_id: String,
    task_id: Option<String>,
    kind: String,
    model: String,
    session_id: Option<String>,
    started_at: i64,
    ended_at: Option<i64>,
    exit_status: String,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    cache_write_tokens: i64,
    cost_usd: f64,
    log_path: Option<String>,
    error: Option<String>,
    report: Option<String>,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<RunRow> for Run {
    type Error = StoreError;

    fn try_from(r: RunRow) -> StoreResult<Self> {
        Ok(Run {
            id: r.id,
            project_id: r.project_id,
            task_id: r.task_id,
            kind: parse(&r.kind)?,
            model: r.model,
            session_id: r.session_id,
            started_at: r.started_at,
            ended_at: r.ended_at,
            exit_status: parse(&r.exit_status)?,
            usage: Usage {
                input_tokens: r.input_tokens,
                output_tokens: r.output_tokens,
                cache_read_tokens: r.cache_read_tokens,
                cache_write_tokens: r.cache_write_tokens,
                cost_usd: r.cost_usd,
            },
            log_path: r.log_path,
            error: r.error,
            report: r
                .report
                .map(|json| from_json("runs.report", &json))
                .transpose()?,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

struct UsageRow {
    input_tokens: i64,
    output_tokens: i64,
    cache_read_tokens: i64,
    cache_write_tokens: i64,
    cost_usd: f64,
}

impl From<UsageRow> for Usage {
    fn from(r: UsageRow) -> Self {
        Usage {
            input_tokens: r.input_tokens,
            output_tokens: r.output_tokens,
            cache_read_tokens: r.cache_read_tokens,
            cache_write_tokens: r.cache_write_tokens,
            cost_usd: r.cost_usd,
        }
    }
}

impl Store {
    /// Creates a run in `running` state and records `run.started`.
    pub async fn create_run(&self, input: &NewRun) -> StoreResult<Run> {
        let id = new_id();
        let now = now_ms();
        let kind = input.kind.as_str();
        let status = RunExitStatus::Running.as_str();
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "INSERT INTO runs (id, project_id, task_id, kind, model, started_at, exit_status, log_path, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            id,
            input.project_id,
            input.task_id,
            kind,
            input.model,
            now,
            status,
            input.log_path,
            now,
            now
        )
        .execute(&mut *tx)
        .await?;
        if let Some(packet) = &input.packet {
            let parts = to_json("run_packets.parts", &packet.parts)?;
            sqlx::query!(
                "INSERT INTO run_packets (run_id, prompt, parts) VALUES (?, ?, ?)",
                id,
                packet.prompt,
                parts
            )
            .execute(&mut *tx)
            .await?;
        }
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::RUN_STARTED,
                Some(&input.project_id),
                input.task_id.as_deref(),
                json!({ "run_id": id, "kind": input.kind, "model": input.model }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_run(&id).await
    }

    /// Loads one run.
    pub async fn get_run(&self, id: &str) -> StoreResult<Run> {
        let row = sqlx::query_as!(
            RunRow,
            "SELECT id, project_id, task_id, kind, model, session_id, started_at, ended_at, exit_status,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd,
                log_path, error, report, created_at, updated_at
             FROM runs WHERE id = ?",
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("run", id))?;
        row.try_into()
    }

    /// What the session of a run was told. `None` for a run whose packet was not kept.
    pub async fn run_packet(&self, run_id: &str) -> StoreResult<Option<Packet>> {
        let row = sqlx::query!(
            "SELECT prompt, parts FROM run_packets WHERE run_id = ?",
            run_id
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(Packet {
                parts: from_json("run_packets.parts", &r.parts)?,
                prompt: r.prompt,
            })
        })
        .transpose()
    }

    /// Runs of a project, newest first.
    pub async fn list_runs(&self, project_id: &str, limit: i64) -> StoreResult<Vec<Run>> {
        let rows = sqlx::query_as!(
            RunRow,
            "SELECT id, project_id, task_id, kind, model, session_id, started_at, ended_at, exit_status,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd,
                log_path, error, report, created_at, updated_at
             FROM runs WHERE project_id = ? ORDER BY started_at DESC, id DESC LIMIT ?",
            project_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Run::try_from).collect()
    }

    /// Runs of a project that started from `from` until just before `until`, oldest first.
    pub async fn runs_between(
        &self,
        project_id: &str,
        from: i64,
        until: i64,
    ) -> StoreResult<Vec<Run>> {
        let rows = sqlx::query_as!(
            RunRow,
            "SELECT id, project_id, task_id, kind, model, session_id, started_at, ended_at, exit_status,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd,
                log_path, error, report, created_at, updated_at
             FROM runs WHERE project_id = ? AND started_at >= ? AND started_at < ? ORDER BY started_at, id",
            project_id,
            from,
            until
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Run::try_from).collect()
    }

    /// Runs of a task, newest first.
    pub async fn list_task_runs(&self, task_id: &str) -> StoreResult<Vec<Run>> {
        let rows = sqlx::query_as!(
            RunRow,
            "SELECT id, project_id, task_id, kind, model, session_id, started_at, ended_at, exit_status,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd,
                log_path, error, report, created_at, updated_at
             FROM runs WHERE task_id = ? ORDER BY started_at DESC, id DESC",
            task_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Run::try_from).collect()
    }

    /// Records the Claude Code session id once the stream reports it.
    pub async fn set_run_session(&self, id: &str, session_id: &str) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE runs SET session_id = ?, updated_at = ? WHERE id = ?",
            session_id,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records another model than the one that was asked for, when it is the one that answered.
    pub async fn set_run_model(&self, id: &str, model: &str) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE runs SET model = ?, updated_at = ? WHERE id = ?",
            model,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Keeps what the verifier found about a run's work.
    pub async fn set_run_report(&self, id: &str, report: &Report) -> StoreResult<()> {
        let json = to_json("runs.report", report)?;
        let now = now_ms();
        sqlx::query!(
            "UPDATE runs SET report = ?, updated_at = ? WHERE id = ?",
            json,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Overwrites a run's usage counters with the latest totals.
    pub async fn set_run_usage(&self, id: &str, usage: &Usage) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE runs SET input_tokens = ?, output_tokens = ?, cache_read_tokens = ?,
                cache_write_tokens = ?, cost_usd = ?, updated_at = ? WHERE id = ?",
            usage.input_tokens,
            usage.output_tokens,
            usage.cache_read_tokens,
            usage.cache_write_tokens,
            usage.cost_usd,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Marks a running run finished and records `run.ended`. A run ends once: a second call is refused.
    pub async fn finish_run(
        &self,
        id: &str,
        status: RunExitStatus,
        error: Option<&str>,
    ) -> StoreResult<Run> {
        self.end_run(id, status, error, now_ms()).await
    }

    /// [`Store::finish_run`] for a run that ended at `ended_at`.
    async fn end_run(
        &self,
        id: &str,
        status: RunExitStatus,
        error: Option<&str>,
        ended_at: i64,
    ) -> StoreResult<Run> {
        let run = self.get_run(id).await?;
        let now = now_ms();
        let s = status.as_str();
        let mut tx = self.begin_write().await?;
        let done = sqlx::query!(
            "UPDATE runs SET exit_status = ?, error = ?, ended_at = ?, updated_at = ?
             WHERE id = ? AND exit_status = 'running'",
            s,
            error,
            ended_at,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::Invalid("This run has already ended.".into()));
        }
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::RUN_ENDED,
                Some(&run.project_id),
                run.task_id.as_deref(),
                json!({ "run_id": id, "exit_status": status, "error": error }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_run(id).await
    }

    /// Crash recovery: marks every run still `running` as `interrupted` and
    /// returns them so the caller can reset their tasks. Those of a workspace have none.
    pub async fn mark_interrupted_runs(&self) -> StoreResult<Vec<Run>> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE workspace_runs SET exit_status = 'interrupted', error = ?, ended_at = ?
             WHERE exit_status = 'running'",
            STOPPED,
            now
        )
        .execute(&self.pool)
        .await?;
        let rows = sqlx::query_as!(
            RunRow,
            "SELECT id, project_id, task_id, kind, model, session_id, started_at, ended_at, exit_status,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd,
                log_path, error, report, created_at, updated_at
             FROM runs WHERE exit_status = 'running'"
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            // Lodestone can start again days later. The last thing that was written is the last sign of its work.
            let (id, seen_at) = (row.id.clone(), row.updated_at);
            let interrupted = RunExitStatus::Interrupted;
            out.push(
                self.end_run(&id, interrupted, Some(STOPPED), seen_at)
                    .await?,
            );
        }
        Ok(out)
    }

    /// When each task of a project was worked on. Tasks without runs are left out.
    pub async fn task_times(&self, project_id: &str) -> StoreResult<Vec<TaskTimes>> {
        let rows = sqlx::query_as!(
            TaskTimes,
            r#"SELECT task_id AS "task_id!: String", MIN(started_at) AS "from!: i64",
                CASE WHEN SUM(ended_at IS NULL) = 0 THEN MAX(ended_at) END AS "until?: i64"
               FROM runs WHERE project_id = ? AND task_id IS NOT NULL
               GROUP BY task_id ORDER BY 2, 1"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Total usage of a project.
    pub async fn usage_for_project(&self, project_id: &str) -> StoreResult<Usage> {
        let row = sqlx::query_as!(
            UsageRow,
            r#"SELECT COALESCE(SUM(input_tokens), 0) AS "input_tokens!: i64",
                COALESCE(SUM(output_tokens), 0) AS "output_tokens!: i64",
                COALESCE(SUM(cache_read_tokens), 0) AS "cache_read_tokens!: i64",
                COALESCE(SUM(cache_write_tokens), 0) AS "cache_write_tokens!: i64",
                COALESCE(SUM(cost_usd), 0.0) AS "cost_usd!: f64"
               FROM runs WHERE project_id = ?"#,
            project_id
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use lodestone_domain::packet::{PacketPart, PartKind};
    use lodestone_domain::verify::{Check, CheckKind, CheckStatus};

    #[tokio::test]
    async fn lifecycle_and_usage() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let run = store
            .create_run(&NewRun {
                project_id: p.id.clone(),
                task_id: None,
                kind: RunKind::Route,
                model: "haiku".into(),
                log_path: None,
                packet: None,
            })
            .await
            .unwrap();
        assert_eq!(run.exit_status, RunExitStatus::Running);

        assert_eq!(run.report, None);
        let report = Report {
            checks: vec![Check::new(CheckKind::Test, CheckStatus::Failed, "1 failed")],
            criteria: vec![],
        };
        store.set_run_report(&run.id, &report).await.unwrap();
        assert_eq!(store.get_run(&run.id).await.unwrap().report, Some(report));

        store.set_run_session(&run.id, "sess-1").await.unwrap();
        let usage = Usage {
            input_tokens: 10,
            output_tokens: 20,
            cache_read_tokens: 100,
            cache_write_tokens: 5,
            cost_usd: 0.25,
        };
        store.set_run_usage(&run.id, &usage).await.unwrap();
        let done = store
            .finish_run(&run.id, RunExitStatus::Success, None)
            .await
            .unwrap();
        assert_eq!(done.session_id.as_deref(), Some("sess-1"));
        assert_eq!(done.usage, usage);
        assert!(done.ended_at.is_some());

        assert_eq!(store.usage_for_project(&p.id).await.unwrap(), usage);
        assert_eq!(store.list_runs(&p.id, 10).await.unwrap().len(), 1);

        // A finished run stays as it ended.
        let late = store
            .finish_run(&run.id, RunExitStatus::Failed, Some("late"))
            .await;
        assert!(matches!(late, Err(StoreError::Invalid(_))));
        let kept = store.get_run(&run.id).await.unwrap();
        assert_eq!(
            (kept.exit_status, kept.error),
            (RunExitStatus::Success, None)
        );
    }

    #[tokio::test]
    async fn a_run_can_keep_what_its_session_was_told() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let packet = Packet {
            prompt: "Add a rate".into(),
            parts: vec![PacketPart {
                kind: PartKind::Task,
                tokens: 3,
                note: "from the plan".into(),
            }],
        };
        let mut input = NewRun {
            project_id: p.id.clone(),
            task_id: None,
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: Some(packet.clone()),
        };
        let with = store.create_run(&input).await.unwrap();
        input.packet = None;
        let without = store.create_run(&input).await.unwrap();
        assert_eq!(store.run_packet(&with.id).await.unwrap(), Some(packet));
        assert_eq!(store.run_packet(&without.id).await.unwrap(), None);
        // It goes with its run.
        store.delete_project(&p.id).await.unwrap();
        assert_eq!(store.run_packet(&with.id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn crash_recovery_marks_running_runs() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let input = NewRun {
            project_id: p.id.clone(),
            task_id: None,
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let a = store.create_run(&input).await.unwrap();
        let b = store.create_run(&input).await.unwrap();
        store
            .finish_run(&b.id, RunExitStatus::Success, None)
            .await
            .unwrap();
        let interrupted = store.mark_interrupted_runs().await.unwrap();
        assert_eq!(interrupted.len(), 1);
        assert_eq!(interrupted[0].id, a.id);
        assert_eq!(interrupted[0].exit_status, RunExitStatus::Interrupted);
        assert!(store.mark_interrupted_runs().await.unwrap().is_empty());
    }

    /// Writes when a run began and was last heard of, and when it ended.
    async fn set_times(store: &Store, id: &str, began: i64, seen: i64, ended: Option<i64>) {
        sqlx::query("UPDATE runs SET started_at = ?, updated_at = ?, ended_at = ? WHERE id = ?")
            .bind(began)
            .bind(seen)
            .bind(ended)
            .bind(id)
            .execute(&store.pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_task_was_worked_on_from_its_first_run_to_its_last() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let mut ids = Vec::new();
        for title in ["two runs", "still runs", "never ran"] {
            let new = crate::NewTask {
                project_id: p.id.clone(),
                title: title.into(),
                ..Default::default()
            };
            ids.push(store.create_task(&new).await.unwrap().id);
        }
        let run = |task: Option<&String>| NewRun {
            project_id: p.id.clone(),
            task_id: task.cloned(),
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        // Sizing the request belongs to no task.
        store.create_run(&run(None)).await.unwrap();
        for (task, began, ended) in [
            (0, 500, Some(900)),
            (0, 100, Some(300)),
            (1, 600, Some(700)),
            (1, 800, None),
        ] {
            let made = store.create_run(&run(ids.get(task))).await.unwrap();
            set_times(&store, &made.id, began, began, ended).await;
        }
        let times = |task: usize, from, until| TaskTimes {
            task_id: ids[task].clone(),
            from,
            until,
        };
        let found = store.task_times(&p.id).await.unwrap();
        assert_eq!(found, [times(0, 100, Some(900)), times(1, 600, None)]);
        assert!(store.task_times("other").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_run_that_a_crash_ended_was_over_when_it_was_last_heard_of() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let input = NewRun {
            project_id: p.id.clone(),
            task_id: None,
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = store.create_run(&input).await.unwrap();
        set_times(&store, &run.id, 1_000, 5_000, None).await;
        let found = store.mark_interrupted_runs().await.unwrap();
        assert_eq!(found[0].ended_at, Some(5_000));
    }
}
