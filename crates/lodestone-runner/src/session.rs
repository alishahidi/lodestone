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

use crate::circles::{LoopDetector, Repeated, ToolUsed};
use crate::steering::{heard_line, Order, Orders, Steering, Talk};
use crate::stream::{parse_line, ResultEvent, StreamEvent};
use crate::tracking::UsageTracker;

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
    /// The model that answered. It is not always the one that was asked for.
    pub model: Option<String>,
    /// Claude's final text.
    pub result_text: Option<String>,
    /// The answer in the form of the JSON Schema, when the run was given one.
    pub structured_output: Option<serde_json::Value>,
    /// Final usage (authoritative when a result event arrived).
    pub usage: Usage,
    /// Turns used.
    pub num_turns: Option<u32>,
    /// Readable error, when it did not succeed.
    pub error: Option<String>,
    /// When the limit of the user's plan ends that refused the last request, in milliseconds since 1970.
    pub limited_until: Option<i64>,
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
    /// The session has read a message of the user.
    Heard {
        /// The message.
        message_id: String,
    },
    /// The same error came back too often. The run is stopped for it.
    Circles {
        /// The line that tells what went wrong, as it was written: it can hold a secret. Empty when
        /// the error had no words.
        error: String,
        /// How often it came.
        count: u32,
        /// The tool call that failed with it first.
        first_call: String,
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
    /// Talks to the session, when it takes messages.
    pub steering: Option<Steering>,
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
            model: None,
            result_text: None,
            structured_output: None,
            usage: Usage::default(),
            num_turns: None,
            error: Some("The run ended without reporting an outcome.".into()),
            limited_until: None,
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
    /// Kills the process tree (SIGKILL or equivalent), also when its leader is already gone.
    fn kill(&mut self) -> impl std::future::Future<Output = ()> + Send;
    /// Waits for exit and returns the exit code (None when killed by a signal). Safe to drop and
    /// call again; not called again once it returned.
    fn wait(&mut self) -> impl std::future::Future<Output = Option<i32>> + Send;
    /// The last stderr lines.
    fn stderr_tail(&mut self) -> impl std::future::Future<Output = String> + Send;
}

/// Options for the driver.
pub(crate) struct DriveOptions {
    pub log_path: Option<PathBuf>,
    /// What nobody may read of what it writes.
    pub hidden: crate::spec::Hidden,
    pub loop_threshold: Option<u32>,
    /// What the session had cost before.
    pub cost_before: f64,
    /// Time between terminate and kill.
    pub grace: Duration,
}

/// Mutable per-run state.
struct State {
    tracker: UsageTracker,
    loops: Option<LoopDetector>,
    /// The tools that run now, by their calls.
    tools: HashMap<String, ToolUsed>,
    session_id: Option<String>,
    result: Option<ResultEvent>,
    /// The conversation, when the session takes messages.
    talk: Option<Talk>,
    /// How many subagents work in the background.
    subagents: u32,
    /// The last round was over before the session had read what it was told. Another one follows.
    was_empty: bool,
    /// The error that the session was stopped for.
    circles: Option<Repeated>,
    /// When the limit of the plan ends, while it refuses requests.
    limited_until: Option<i64>,
}

impl State {
    /// The session has nothing to say until its subagents in the background are done. Then it goes on
    /// by itself, with another round.
    fn waits_for_subagents(&self) -> bool {
        self.subagents > 0 && self.result.as_ref().is_some_and(|r| !r.is_error)
    }

    /// Nothing more is expected from the session.
    fn is_done(&self) -> bool {
        self.result.is_some() && !self.waits_for_subagents()
    }
}

/// How long Claude Code may stay after its result, or after it closed stdout, before it is ended.
const LINGER: Duration = Duration::from_secs(10);
/// How long subagents in the background may say nothing before the session is ended. The longest
/// command they can run takes 10 minutes.
const SILENCE: Duration = Duration::from_secs(15 * 60);
/// How long to wait for more output once the process is gone, or was killed.
const DRAIN: Duration = Duration::from_secs(1);

/// What the driver does next, unless output, an exit or a cancel comes first.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    /// End the process tree: the grace period, [`LINGER`] or [`SILENCE`] is over.
    Kill,
    /// Stop reading: whatever still holds stdout is not Claude Code.
    GiveUp,
}

/// Emits the events on `stdout` until the process is gone and its output is read, then sends
/// `Finished`. Nothing the run started stays behind, however it ended.
pub(crate) async fn drive<R, T>(
    stdout: R,
    mut term: T,
    opts: DriveOptions,
    tx: mpsc::Sender<RunnerEvent>,
    canceller: Canceller,
    mut cancel_rx: watch::Receiver<Option<CancelReason>>,
    talk: Option<(Talk, Orders)>,
) where
    R: AsyncRead + Unpin + Send,
    T: Terminator,
{
    let mut log = match &opts.log_path {
        Some(p) => open_log(p).await,
        None => None,
    };
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    let (talk, mut orders) = talk.unzip();
    let mut st = State {
        talk,
        tracker: UsageTracker::going_on(opts.cost_before),
        loops: opts.loop_threshold.map(LoopDetector::new),
        tools: HashMap::new(),
        session_id: None,
        result: None,
        subagents: 0,
        was_empty: false,
        circles: None,
        limited_until: None,
    };

    let mut stdout_open = true;
    let mut cancelling = false;
    // A paused session was told to end.
    let mut ended = false;
    // Set when the process exits; the inner value is its exit code.
    let mut exited: Option<Option<i32>> = None;
    let mut next: Option<(Next, Instant)> = None;

    while stdout_open || exited.is_none() {
        let deadline = next.map_or_else(Instant::now, |(_, at)| at);
        tokio::select! {
            // Safe to interrupt: a half-read line stays in `line` and is completed next time.
            read = reader.read_until(b'\n', &mut line), if stdout_open => {
                if let Err(e) = &read {
                    let _ = tx.send(RunnerEvent::Warning { message: format!("stream read error: {e}") }).await;
                }
                if line.is_empty() || read.is_err() {
                    stdout_open = false;
                } else {
                    // Tools can print any bytes; one bad byte must not cost the whole run.
                    if !opts.hidden.0.is_empty() {
                        let clean = opts.hidden.take_out(&String::from_utf8_lossy(&line));
                        line = clean.into_bytes();
                    }
                    let text = String::from_utf8_lossy(&line);
                    let quiet = canceller.reason().is_some();
                    let waited = st.waits_for_subagents();
                    let handled = handle_line(text.trim_end(), &mut st, &tx, quiet).await;
                    if let Some(f) = log.as_mut() {
                        let raw: &[u8] = match &handled.log {
                            Some(other) => other.as_bytes(),
                            None => &line,
                        };
                        let _ = f.write_all(raw).await;
                    }
                    if let Some(repeated) = handled.circles {
                        canceller.cancel(CancelReason::LoopDetected);
                        // Another reason can have been first.
                        if canceller.reason() == Some(CancelReason::LoopDetected) {
                            st.circles = Some(repeated.clone());
                            let Repeated { error, count, first_call } = repeated;
                            let _ = tx.send(RunnerEvent::Circles { error, count, first_call }).await;
                        }
                    }
                    let going_on = handled.new_round || waited;
                    if going_on && !cancelling && !ended {
                        next = None;
                    }
                    line.clear();
                }
                if exited.is_some() {
                    next = Some((Next::GiveUp, Instant::now() + DRAIN));
                } else if next.is_none() && (st.is_done() || st.was_empty || !stdout_open) {
                    next = Some((Next::Kill, Instant::now() + LINGER));
                } else if next.is_none() && st.waits_for_subagents() {
                    next = Some((Next::Kill, Instant::now() + SILENCE));
                }
            },
            order = next_order(&mut orders) => {
                if let Some(talk) = &mut st.talk {
                    talk.follow(order);
                }
            },
            code = term.wait(), if exited.is_none() => {
                exited = Some(code);
                // Helpers it left behind would keep running, and can keep stdout open for ever.
                term.kill().await;
                next = Some((Next::GiveUp, Instant::now() + DRAIN));
            },
            changed = cancel_rx.changed(), if !cancelling => {
                cancelling = true;
                if st.waits_for_subagents() {
                    // It said something, but it was not done.
                    st.result = None;
                }
                if changed.is_ok() && exited.is_none() {
                    term.terminate().await;
                    next = Some((Next::Kill, Instant::now() + opts.grace));
                }
            },
            _ = tokio::time::sleep_until(deadline), if next.is_some() => {
                if next.is_some_and(|(action, _)| action == Next::GiveUp) {
                    break;
                }
                term.kill().await;
                next = Some((Next::GiveUp, Instant::now() + DRAIN));
            },
        }
        if exited.is_some() || cancelling || ended {
            continue;
        }
        let was_told = st.talk.as_ref().is_some_and(Talk::is_interrupted);
        let told_now = st.talk.as_mut().is_some_and(Talk::interrupt_if_due);
        let waits = st.waits_for_subagents();
        // Messages that still wait would start another round. And while only subagents work, there
        // is no round that the interrupt could end.
        if (was_told && st.result.is_some()) || (told_now && waits) {
            if waits {
                // It said something, but it was not done.
                st.result = None;
            }
            ended = true;
            term.terminate().await;
            next = Some((Next::Kill, Instant::now() + opts.grace));
        } else if told_now {
            next = Some((Next::Kill, Instant::now() + LINGER));
        }
    }

    if let Some(f) = log.as_mut() {
        let _ = f.flush().await;
    }
    let stderr_tail = opts.hidden.take_out(&term.stderr_tail().await);
    let outcome = build_outcome(st, canceller.reason(), exited.flatten(), stderr_tail);
    let _ = tx.send(RunnerEvent::Finished { outcome }).await;
}

/// The next order. Waits for ever when there can be none.
async fn next_order(orders: &mut Option<Orders>) -> Order {
    if let Some(taken) = orders {
        if let Some(order) = taken.recv().await {
            return order;
        }
    }
    *orders = None;
    std::future::pending().await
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

/// What follows from a line.
#[derive(Debug, Default)]
struct Handled {
    /// The line has an error that came back too often.
    circles: Option<Repeated>,
    /// What the log gets instead of the line. Nothing, when it is empty.
    log: Option<String>,
    /// A message made the session go on after its result.
    new_round: bool,
}

/// Processes one line.
/// After a cancel (`quiet`), usage is still counted (those tokens were
/// spent) but no stream events are emitted and the guards are off.
async fn handle_line(
    line: &str,
    st: &mut State,
    tx: &mpsc::Sender<RunnerEvent>,
    quiet: bool,
) -> Handled {
    let mut handled = Handled::default();
    let events = match parse_line(line) {
        Ok(ev) => ev,
        Err(e) => {
            tracing::warn!(error = %e, "skipping stream line");
            let _ = tx
                .send(RunnerEvent::Warning {
                    message: e.to_string(),
                })
                .await;
            return handled;
        }
    };
    for event in events {
        match &event {
            StreamEvent::Init { session_id, .. } => {
                st.session_id.clone_from(session_id);
                let was_empty = std::mem::take(&mut st.was_empty);
                handled.new_round = st.result.take().is_some() || was_empty;
                st.tracker.next_round();
            }
            StreamEvent::Heard { uuid, .. } => {
                let Some(talk) = &mut st.talk else { continue };
                if talk.is_known_prompt(uuid) {
                    handled.log = Some(String::new());
                } else if let Some(message) = talk.heard(uuid) {
                    handled.log = heard_line(line, &message.text);
                    let message_id = message.id;
                    let _ = tx.send(RunnerEvent::Heard { message_id }).await;
                }
                continue;
            }
            StreamEvent::ToolUse {
                id,
                name,
                input,
                parent_tool_use_id,
                ..
            } => {
                let by = parent_tool_use_id.as_deref();
                if let Some(talk) = &mut st.talk {
                    talk.tool_starts(id, by);
                }
                st.tools.insert(id.clone(), ToolUsed::new(by, name, input));
            }
            StreamEvent::ToolResult {
                tool_use_id,
                is_error,
                content,
                parent_tool_use_id,
                ..
            } => {
                if let Some(talk) = &mut st.talk {
                    talk.tool_ends(tool_use_id);
                }
                let used = st.tools.remove(tool_use_id).unwrap_or_else(|| {
                    ToolUsed::new(parent_tool_use_id.as_deref(), "", &serde_json::Value::Null)
                });
                match st.loops.as_mut().filter(|_| !quiet) {
                    Some(loops) if *is_error => {
                        let repeated = loops.record_error(tool_use_id, &used, content);
                        handled.circles = handled.circles.or(repeated);
                    }
                    Some(loops) => loops.record_success(&used),
                    None => {}
                }
            }
            StreamEvent::Subagents { running } => st.subagents = *running,
            StreamEvent::SubagentEnded { call, .. } => {
                if let Some(talk) = &mut st.talk {
                    talk.tool_ends(call);
                }
            }
            StreamEvent::Text { .. } => {
                if let Some(talk) = &mut st.talk {
                    talk.has_answered();
                }
            }
            StreamEvent::MessageUsage {
                message_id,
                usage,
                model,
                parent_tool_use_id,
            } => {
                match model {
                    // The model of the run is that of the session itself.
                    Some(model) if parent_tool_use_id.is_none() => {
                        st.tracker.record_model(message_id, model);
                    }
                    _ => {}
                }
                if parent_tool_use_id.is_some() && st.result.is_some() {
                    // It works on while the session waits. The next result has its tokens.
                    st.tracker.next_round();
                }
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
                // A session that goes on after its subagents were stopped begins like this.
                st.was_empty = !r.is_error && r.num_turns == Some(0);
                st.result = (!st.was_empty).then(|| r.clone());
                let goes_on = st.was_empty || st.waits_for_subagents();
                if let Some(talk) = &mut st.talk {
                    talk.round_ends(goes_on);
                    if r.is_error && talk.is_interrupted() {
                        // To Claude Code a pause is an error. To the user who asked for it, it is none.
                        handled.log = Some(String::new());
                    }
                }
                let _ = tx
                    .send(RunnerEvent::Usage {
                        usage: st.tracker.total(),
                    })
                    .await;
            }
            StreamEvent::PlanLimit { until } => st.limited_until = *until,
            StreamEvent::Other { kind } => tracing::debug!(kind, "unhandled stream event"),
            _ => {}
        }
        if !quiet && !matches!(event, StreamEvent::MessageUsage { .. }) {
            let _ = tx.send(RunnerEvent::Stream { event }).await;
        }
    }
    handled
}

fn build_outcome(
    st: State,
    cancelled: Option<CancelReason>,
    exit_code: Option<i32>,
    stderr_tail: String,
) -> RunOutcome {
    let usage = st.tracker.total();
    let model = st.tracker.model().map(str::to_owned);
    let result_text = st.result.as_ref().and_then(|r| r.result.clone());
    let structured_output = st.result.as_ref().and_then(|r| r.structured_output.clone());
    let num_turns = st.result.as_ref().and_then(|r| r.num_turns);
    let paused = st.talk.as_ref().is_some_and(Talk::is_interrupted);
    let unfinished = st.waits_for_subagents();
    let (exit_status, error) = match (cancelled, &st.result) {
        // It was done when the limit was reached. What is paid for is not thrown away.
        (None | Some(CancelReason::BudgetStop), Some(r))
            if !r.is_error && r.subtype == "success" && !unfinished =>
        {
            (RunExitStatus::Success, None)
        }
        (Some(reason), _) => (
            reason.exit_status(),
            Some(cancel_message(reason, st.circles.as_ref())),
        ),
        (None, _) if paused => (RunExitStatus::Paused, Some("Paused.".into())),
        (None, Some(_)) if unfinished => (
            RunExitStatus::Failed,
            Some("Claude Code ended before its subagents were done.".into()),
        ),
        (None, Some(r)) if r.subtype == "error_max_turns" => (
            RunExitStatus::MaxTurns,
            Some(first_or(&r.errors, "Reached the maximum number of turns.")),
        ),
        (None, Some(r)) => (
            RunExitStatus::Failed,
            Some(first_or(
                &r.errors,
                // Some failures, such as a bad key, give their reason only as the result text.
                &match r.result.as_deref().map(str::trim) {
                    Some(text) if !text.is_empty() => text.to_owned(),
                    _ => format!("Claude reported an error ({}).", r.subtype),
                },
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
        model,
        result_text,
        structured_output,
        usage,
        num_turns,
        error,
        limited_until: st.limited_until,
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

fn cancel_message(reason: CancelReason, circles: Option<&Repeated>) -> String {
    match reason {
        CancelReason::User => "Cancelled.".into(),
        CancelReason::BudgetStop => "Stopped: a budget reached its stop threshold.".into(),
        CancelReason::LoopDetected => match circles {
            None => "Stopped: the same error came back again and again.".into(),
            Some(Repeated { error, count, .. }) if error.is_empty() => {
                format!("Stopped: the same error came back {count} times.")
            }
            Some(Repeated { error, count, .. }) => {
                format!("Stopped: the same error came back {count} times: \"{error}\"")
            }
        },
        CancelReason::Drift => "Stopped: the session left its task.".into(),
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
