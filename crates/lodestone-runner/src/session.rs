//! The run driver shared by the real and the fake runner: reads stream
//! lines, emits typed events, tracks usage, detects loops and handles
//! cancellation, then reports a [`RunOutcome`].

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

use lodestone_domain::{RunExitStatus, Usage};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use crate::stream::{parse_line, ResultEvent, StreamEvent};
use crate::tracking::{LoopDetector, UsageTracker};

/// Why a run was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CancelReason {
    /// The user pressed cancel (or pause-all).
    User,
    /// A budget reached its stop threshold.
    BudgetStop,
    /// The same tool error repeated too often.
    LoopDetected,
    /// The drift check found the run off track.
    Drift,
}

impl CancelReason {
    /// The run exit status this reason maps to.
    pub fn exit_status(self) -> RunExitStatus {
        match self {
            CancelReason::User => RunExitStatus::Cancelled,
            CancelReason::BudgetStop => RunExitStatus::BudgetStopped,
            CancelReason::LoopDetected => RunExitStatus::LoopDetected,
            CancelReason::Drift => RunExitStatus::Drifted,
        }
    }
}

/// Final report of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunOutcome {
    /// How the run ended.
    pub exit_status: RunExitStatus,
    /// Claude Code session id.
    pub session_id: Option<String>,
    /// Claude's final text.
    pub result_text: Option<String>,
    /// Final usage (authoritative when a result event arrived).
    pub usage: Usage,
    /// Turns used.
    pub num_turns: Option<u32>,
    /// Readable error, when it did not succeed.
    pub error: Option<String>,
    /// Process exit code, when it exited normally.
    pub exit_code: Option<i32>,
    /// Last lines of stderr, for diagnostics.
    pub stderr_tail: String,
}

/// Something that happened during a run, in order. The last event is always
/// [`RunnerEvent::Finished`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunnerEvent {
    /// A parsed stream event.
    Stream {
        /// The event.
        event: StreamEvent,
    },
    /// Running usage totals changed.
    Usage {
        /// Totals so far.
        usage: Usage,
    },
    /// A line could not be parsed (logged, not fatal).
    Warning {
        /// Description.
        message: String,
    },
    /// The run ended.
    Finished {
        /// The outcome.
        outcome: RunOutcome,
    },
}

/// Cancels a run. Cheap to clone; the first reason wins.
#[derive(Debug, Clone)]
pub struct Canceller {
    tx: std::sync::Arc<watch::Sender<Option<CancelReason>>>,
}

impl Canceller {
    pub(crate) fn new() -> (Self, watch::Receiver<Option<CancelReason>>) {
        let (tx, rx) = watch::channel(None);
        (
            Self {
                tx: std::sync::Arc::new(tx),
            },
            rx,
        )
    }

    /// Requests cancellation. Ignored if the run is already cancelled.
    pub fn cancel(&self, reason: CancelReason) {
        self.tx.send_if_modified(|cur| {
            if cur.is_none() {
                *cur = Some(reason);
                true
            } else {
                false
            }
        });
    }

    /// The reason given, if cancellation was requested.
    pub fn reason(&self) -> Option<CancelReason> {
        *self.tx.borrow()
    }
}

/// A started run: its event stream and a way to cancel it.
#[derive(Debug)]
pub struct RunHandle {
    /// Events in order; ends with [`RunnerEvent::Finished`].
    pub events: mpsc::Receiver<RunnerEvent>,
    /// Cancels the run.
    pub canceller: Canceller,
}

impl RunHandle {
    /// Drains events until the run finishes and returns the outcome,
    /// calling `on_event` for every event before `Finished`.
    pub async fn wait_with(mut self, mut on_event: impl FnMut(&RunnerEvent)) -> RunOutcome {
        while let Some(ev) = self.events.recv().await {
            if let RunnerEvent::Finished { outcome } = ev {
                return outcome;
            }
            on_event(&ev);
        }
        RunOutcome {
            exit_status: RunExitStatus::Failed,
            session_id: None,
            result_text: None,
            usage: Usage::default(),
            num_turns: None,
            error: Some("The run ended without reporting an outcome.".into()),
            exit_code: None,
            stderr_tail: String::new(),
        }
    }

    /// Drains events and returns the outcome.
    pub async fn wait(self) -> RunOutcome {
        self.wait_with(|_| {}).await
    }
}

/// How the driver stops the underlying process (or fake).
pub(crate) trait Terminator: Send {
    /// Asks the process tree to stop (SIGTERM or equivalent).
    fn terminate(&mut self) -> impl std::future::Future<Output = ()> + Send;
    /// Kills the process tree (SIGKILL or equivalent).
    fn kill(&mut self) -> impl std::future::Future<Output = ()> + Send;
    /// Waits for exit and returns the exit code (None when killed by a signal).
    fn wait(&mut self) -> impl std::future::Future<Output = Option<i32>> + Send;
    /// The last stderr lines.
    fn stderr_tail(&self) -> String;
}

/// Options for the driver.
pub(crate) struct DriveOptions {
    pub log_path: Option<PathBuf>,
    pub loop_threshold: Option<u32>,
    /// Time between terminate and kill.
    pub grace: Duration,
}

/// Mutable per-run state.
struct State {
    tracker: UsageTracker,
    loops: Option<LoopDetector>,
    tool_names: HashMap<String, String>,
    session_id: Option<String>,
    result: Option<ResultEvent>,
}

/// Reads `stdout` to the end, emitting events, then sends `Finished`.
pub(crate) async fn drive<R, T>(
    stdout: R,
    mut term: T,
    opts: DriveOptions,
    tx: mpsc::Sender<RunnerEvent>,
    canceller: Canceller,
    mut cancel_rx: watch::Receiver<Option<CancelReason>>,
) where
    R: AsyncRead + Unpin + Send,
    T: Terminator,
{
    let mut log = match &opts.log_path {
        Some(p) => open_log(p).await,
        None => None,
    };
    let mut lines = BufReader::new(stdout).lines();
    let mut st = State {
        tracker: UsageTracker::default(),
        loops: opts.loop_threshold.map(LoopDetector::new),
        tool_names: HashMap::new(),
        session_id: None,
        result: None,
    };

    // Set once cancellation starts: when to escalate to kill, and when to give up reading.
    let mut kill_at: Option<Instant> = None;
    let mut give_up_at: Option<Instant> = None;
    let far = Instant::now() + Duration::from_secs(365 * 24 * 3600);

    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    if let Some(f) = log.as_mut() {
                        let _ = f.write_all(line.as_bytes()).await;
                        let _ = f.write_all(b"\n").await;
                    }
                    let quiet = canceller.reason().is_some();
                    if let Some(reason) = handle_line(&line, &mut st, &tx, quiet).await {
                        canceller.cancel(reason);
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    let _ = tx.send(RunnerEvent::Warning { message: format!("stream read error: {e}") }).await;
                    break;
                }
            },
            changed = cancel_rx.changed(), if kill_at.is_none() => {
                if changed.is_ok() && cancel_rx.borrow().is_some() {
                    term.terminate().await;
                    kill_at = Some(Instant::now() + opts.grace);
                }
            },
            _ = tokio::time::sleep_until(kill_at.unwrap_or(far)), if kill_at.is_some() && give_up_at.is_none() => {
                term.kill().await;
                give_up_at = Some(Instant::now() + Duration::from_secs(2));
            },
            _ = tokio::time::sleep_until(give_up_at.unwrap_or(far)), if give_up_at.is_some() => break,
        }
    }

    if let Some(f) = log.as_mut() {
        let _ = f.flush().await;
    }
    let exit_code = term.wait().await;
    let outcome = build_outcome(st, canceller.reason(), exit_code, term.stderr_tail());
    let _ = tx.send(RunnerEvent::Finished { outcome }).await;
}

async fn open_log(path: &PathBuf) -> Option<tokio::fs::File> {
    if let Some(dir) = path.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }
    match tokio::fs::File::create(path).await {
        Ok(f) => Some(f),
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "cannot open run log");
            None
        }
    }
}

/// Processes one line; returns a cancel reason if the line tripped a guard.
/// After a cancel (`quiet`), usage is still counted (those tokens were
/// spent) but no stream events are emitted and the guards are off.
async fn handle_line(
    line: &str,
    st: &mut State,
    tx: &mpsc::Sender<RunnerEvent>,
    quiet: bool,
) -> Option<CancelReason> {
    let events = match parse_line(line) {
        Ok(ev) => ev,
        Err(e) => {
            tracing::warn!(error = %e, "skipping stream line");
            let _ = tx
                .send(RunnerEvent::Warning {
                    message: e.to_string(),
                })
                .await;
            return None;
        }
    };
    let mut cancel = None;
    for event in events {
        match &event {
            StreamEvent::Init { session_id, .. } => st.session_id.clone_from(session_id),
            StreamEvent::ToolUse { id, name, .. } => {
                st.tool_names.insert(id.clone(), name.clone());
            }
            StreamEvent::ToolResult {
                tool_use_id,
                is_error: true,
                content,
            } => {
                let tool = st.tool_names.get(tool_use_id).map_or("", String::as_str);
                if !quiet
                    && st
                        .loops
                        .as_mut()
                        .is_some_and(|d| d.record_error(tool, content))
                {
                    cancel = Some(CancelReason::LoopDetected);
                }
            }
            StreamEvent::MessageUsage {
                message_id, usage, ..
            } => {
                if st.tracker.record_message(message_id, *usage) {
                    let _ = tx
                        .send(RunnerEvent::Usage {
                            usage: st.tracker.total(),
                        })
                        .await;
                }
            }
            StreamEvent::Result(r) => {
                st.tracker.record_result(r);
                if st.session_id.is_none() {
                    st.session_id.clone_from(&r.session_id);
                }
                st.result = Some(r.clone());
                let _ = tx
                    .send(RunnerEvent::Usage {
                        usage: st.tracker.total(),
                    })
                    .await;
            }
            StreamEvent::Other { kind } => tracing::debug!(kind, "unhandled stream event"),
            _ => {}
        }
        if !quiet && !matches!(event, StreamEvent::MessageUsage { .. }) {
            let _ = tx.send(RunnerEvent::Stream { event }).await;
        }
    }
    cancel
}

fn build_outcome(
    st: State,
    cancelled: Option<CancelReason>,
    exit_code: Option<i32>,
    stderr_tail: String,
) -> RunOutcome {
    let usage = st.tracker.total();
    let result_text = st.result.as_ref().and_then(|r| r.result.clone());
    let num_turns = st.result.as_ref().and_then(|r| r.num_turns);
    let (exit_status, error) = match (cancelled, &st.result) {
        (Some(reason), _) => (reason.exit_status(), Some(cancel_message(reason))),
        (None, Some(r)) if !r.is_error && r.subtype == "success" => (RunExitStatus::Success, None),
        (None, Some(r)) if r.subtype == "error_max_turns" => (
            RunExitStatus::MaxTurns,
            Some(first_or(&r.errors, "Reached the maximum number of turns.")),
        ),
        (None, Some(r)) => (
            RunExitStatus::Failed,
            Some(first_or(
                &r.errors,
                &format!("Claude reported an error ({}).", r.subtype),
            )),
        ),
        (None, None) => {
            let mut msg = match exit_code {
                Some(c) => format!("Claude Code exited with code {c} without a result."),
                None => "Claude Code stopped without a result.".to_owned(),
            };
            if !stderr_tail.trim().is_empty() {
                msg.push('\n');
                msg.push_str(stderr_tail.trim());
            }
            (RunExitStatus::Failed, Some(msg))
        }
    };
    RunOutcome {
        exit_status,
        session_id: st.session_id,
        result_text,
        usage,
        num_turns,
        error,
        exit_code,
        stderr_tail,
    }
}

fn first_or(errors: &[String], fallback: &str) -> String {
    if errors.is_empty() {
        fallback.to_owned()
    } else {
        errors.join("; ")
    }
}

fn cancel_message(reason: CancelReason) -> String {
    match reason {
        CancelReason::User => "Cancelled.".into(),
        CancelReason::BudgetStop => "Stopped: a budget reached its stop threshold.".into(),
        CancelReason::LoopDetected => {
            "Stopped: the same tool error repeated 3 times (loop_detected).".into()
        }
        CancelReason::Drift => "Stopped: the run drifted off its task.".into(),
    }
}

/// Keeps the last `cap` lines of a stream.
#[derive(Debug, Default)]
pub(crate) struct TailBuffer {
    lines: VecDeque<String>,
    cap: usize,
}

impl TailBuffer {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            lines: VecDeque::with_capacity(cap),
            cap,
        }
    }

    pub(crate) fn push(&mut self, line: String) {
        if self.lines.len() == self.cap {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    pub(crate) fn joined(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_last_lines() {
        let mut t = TailBuffer::new(2);
        for l in ["a", "b", "c"] {
            t.push(l.into());
        }
        assert_eq!(t.joined(), "b\nc");
    }

    #[test]
    fn canceller_first_reason_wins() {
        let (c, _rx) = Canceller::new();
        assert_eq!(c.reason(), None);
        c.cancel(CancelReason::BudgetStop);
        c.cancel(CancelReason::User);
        assert_eq!(c.reason(), Some(CancelReason::BudgetStop));
    }
}
