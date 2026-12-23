//! Notes when a session was stopped for going in circles, and how far back it was still fine.

use lodestone_domain::{Checkpoint, Run, RunExitStatus, RunKind, Task, TaskStatus, Timestamp};
use lodestone_store::{event_kinds, NewEvent, Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A session that was stopped because the same error came back again and again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Circles {
    /// The run that was stopped.
    pub run_id: String,
    /// The line that tells what went wrong, without secrets. Empty when the error had no words.
    pub error: String,
    /// How often it came.
    pub count: u32,
    /// The last checkpoint before the error came first. `None` when nothing changed since.
    pub checkpoint_id: Option<String>,
    /// How many checkpoints going back there undoes.
    pub steps: u32,
}

/// What a session tells about its circles, before the checkpoints are looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Round {
    pub error: String,
    pub count: u32,
    /// The tool call that failed with the error first.
    pub first_call: String,
    /// When that was.
    pub since: Timestamp,
}

/// Keeps that a run went in circles, once all its checkpoints are taken.
pub(crate) async fn note(
    store: &Store,
    task: &Task,
    run_id: &str,
    round: Round,
) -> Result<(), StoreError> {
    let all = store.list_checkpoints(&task.id).await?;
    let (checkpoint_id, steps) = before(&all, &round).unzip();
    let circles = Circles {
        run_id: run_id.to_owned(),
        error: round.error,
        count: round.count,
        checkpoint_id,
        steps: steps.unwrap_or(0),
    };
    let (project, id) = (Some(task.project_id.as_str()), Some(task.id.as_str()));
    let event = NewEvent::new(event_kinds::RUN_CIRCLES, project, id, json!(circles));
    store.append_event(&event).await.map(|_| ())
}

/// The last checkpoint before the error, and how many came after it. `None` when that undoes nothing.
fn before(all: &[Checkpoint], round: &Round) -> Option<(String, u32)> {
    // What the failed call itself changed came after the error, also when both have the same time.
    let is_before =
        |c: &Checkpoint| c.created_at <= round.since && c.call.as_ref() != Some(&round.first_call);
    let at = all.iter().rposition(is_before)?;
    let steps = u32::try_from(all.len() - at - 1).ok()?;
    (steps > 0).then(|| (all[at].id.clone(), steps))
}

/// How the newest work on a task went in circles, while the task waits for a person because of it.
pub async fn circles_of(store: &Store, task: &Task) -> Result<Option<Circles>, StoreError> {
    if task.status != TaskStatus::NeedsHuman {
        return Ok(None);
    }
    let runs = store.list_task_runs(&task.id).await?;
    let last = runs.into_iter().find(|r| r.kind == RunKind::Execute);
    // It may wait for another reason since then, such as that the user cancelled the next attempt.
    let why = task.status_reason.as_deref().unwrap_or_default();
    let is_why = |r: &Run| r.error.as_deref().is_some_and(|e| why == e);
    let looped = last.filter(|r| r.exit_status == RunExitStatus::LoopDetected);
    let Some(run) = looped.filter(is_why) else {
        return Ok(None);
    };
    let events = store.list_task_events(&task.id).await?;
    let own = events
        .into_iter()
        .rev()
        .find(|e| e.kind == event_kinds::RUN_CIRCLES && e.payload["run_id"] == run.id.as_str());
    Ok(own.and_then(|e| serde_json::from_value(e.payload).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lodestone_domain::CheckpointKind;

    fn checkpoint(id: &str, call: Option<&str>, created_at: Timestamp) -> Checkpoint {
        Checkpoint {
            id: id.into(),
            task_id: "t".into(),
            run_id: "r".into(),
            kind: CheckpointKind::Edit,
            attempt: 1,
            commit_sha: "c".into(),
            call: call.map(Into::into),
            message: None,
            files: Vec::new(),
            created_at,
        }
    }

    #[test]
    fn it_was_fine_until_the_last_checkpoint_before_the_error() {
        let round = Round {
            error: "boom".into(),
            count: 3,
            first_call: "test".into(),
            since: 20,
        };
        let start = checkpoint("start", None, 5);
        let one = checkpoint("one", Some("edit"), 10);
        assert_eq!(before(&[], &round), None);
        assert_eq!(before(&[start.clone(), one.clone()], &round), None);
        let by_itself = checkpoint("own", Some("test"), 20);
        let two = checkpoint("two", Some("edit-2"), 30);
        let all = [start, one, by_itself, two];
        assert_eq!(before(&all, &round), Some(("one".into(), 2)));
        assert_eq!(before(&all[3..], &round), None, "all came after it");
    }
}
