//! Typed events sent to the UI, and the batcher that limits UI updates.

use std::time::Duration;

use lodestone_domain::Usage;
use lodestone_orchestrator::run::TaskStep;
use lodestone_runner::{Activity, RunnerEvent};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_specta::Event;
use tokio::sync::mpsc;

use crate::closing::AtWork;
use crate::commands::walks::WalkView;

/// How often batched run output is flushed (≤ 10 updates per second).
pub const OUTPUT_FLUSH_INTERVAL: Duration = Duration::from_millis(100);

/// A batch of stream events from one run.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "run:output")]
pub struct RunOutputEvent {
    /// Run id.
    pub run_id: String,
    /// Events since the last batch, in order.
    pub events: Vec<RunnerEvent>,
}

/// Running usage totals of a run.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "run:usage")]
pub struct RunUsageEvent {
    /// Run id.
    pub run_id: String,
    /// Totals so far.
    pub usage: Usage,
}

/// What Claude Code does for a step of the planning. Sent when a run starts and when that changes.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "plan:progress")]
pub struct PlanProgressEvent {
    /// The project being planned.
    pub project_id: String,
    /// The run. Its log is found by it.
    pub run_id: String,
    /// 1, or 2 when Claude Code is asked again after a wrong answer.
    pub attempt: u32,
    /// What it is doing now.
    pub activity: Activity,
}

/// What Claude Code does while it plans a change in several projects. Sent when a run starts and when that changes.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "change:progress")]
pub struct ChangeProgressEvent {
    /// The change set that is planned.
    pub change_id: String,
    /// The run. Its log is found by it.
    pub run_id: String,
    /// 1, or 2 when Claude Code is asked again after a wrong answer.
    pub attempt: u32,
    /// What it is doing now.
    pub activity: Activity,
}

/// What Claude Code does while it reads something from the Inbox. Sent when a run starts and when that changes.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "inbox:progress")]
pub struct InboxProgressEvent {
    /// The drop that is read.
    pub drop_id: String,
    /// The run. Its log is found by it.
    pub run_id: String,
    /// 1, or 2 when Claude Code is asked again after a wrong answer.
    pub attempt: u32,
    /// What it is doing now.
    pub activity: Activity,
}

/// How the work on a task goes. Sent when a part of it begins and when what is done changes.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "task:progress")]
pub struct TaskProgressEvent {
    /// Its project.
    pub project_id: String,
    /// The task.
    pub task_id: String,
    /// The attempt, counted from 1.
    pub attempt: i64,
    /// The part of the work.
    pub step: TaskStep,
    /// What Claude Code is doing now. `None` while the project's own commands run.
    pub activity: Option<Activity>,
}

/// The status of a project or of one of its tasks may be another one. What it is now is in the
/// database.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "work:changed")]
pub struct WorkChangedEvent {
    /// The project.
    pub project_id: String,
}

/// Something of a request changed that is worked through step by step.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "walk:changed")]
pub struct WalkChangedEvent {
    /// The request as it is now.
    pub view: WalkView,
}

/// The user clicked on a notification on their desktop. The window shows what it is about.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "open:place")]
pub struct OpenPlaceEvent {
    /// A path of the app, made of ids only.
    pub path: String,
}

/// The user wants to close the window while something runs, or while it holds words that would be lost. The window asks
/// them whether that may be, and calls `close_shown` when they can read the question.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "close:asked")]
pub struct CloseAskedEvent {
    /// What runs.
    pub at_work: AtWork,
}

/// Forwards runner events to the UI in batches, at most one batch of output
/// and one usage update per [`OUTPUT_FLUSH_INTERVAL`].
pub fn spawn_output_forwarder(
    app: AppHandle,
    run_id: String,
) -> mpsc::UnboundedSender<RunnerEvent> {
    let (tx, mut rx) = mpsc::unbounded_channel::<RunnerEvent>();
    tauri::async_runtime::spawn(async move {
        let mut pending: Vec<RunnerEvent> = Vec::new();
        let mut usage: Option<Usage> = None;
        let mut tick = tokio::time::interval(OUTPUT_FLUSH_INTERVAL);
        loop {
            tokio::select! {
                ev = rx.recv() => match ev {
                    Some(RunnerEvent::Usage { usage: u }) => usage = Some(u),
                    Some(ev) => pending.push(ev),
                    None => {
                        flush(&app, &run_id, &mut pending, &mut usage);
                        break;
                    }
                },
                _ = tick.tick() => flush(&app, &run_id, &mut pending, &mut usage),
            }
        }
    });
    tx
}

fn flush(app: &AppHandle, run_id: &str, pending: &mut Vec<RunnerEvent>, usage: &mut Option<Usage>) {
    if !pending.is_empty() {
        let ev = RunOutputEvent {
            run_id: run_id.to_owned(),
            events: std::mem::take(pending),
        };
        if let Err(e) = ev.emit(app) {
            tracing::warn!(error = %e, "failed to emit run:output");
        }
    }
    if let Some(u) = usage.take() {
        let ev = RunUsageEvent {
            run_id: run_id.to_owned(),
            usage: u,
        };
        if let Err(e) = ev.emit(app) {
            tracing::warn!(error = %e, "failed to emit run:usage");
        }
    }
}
