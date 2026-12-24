//! Spawns the Claude Code CLI headless, parses its stream-json output and tracks usage.
//!
//! [`AgentRunner`] is the seam the orchestrator depends on: [`ClaudeRunner`]
//! runs the real CLI, [`fake::FakeRunner`] replays recorded fixtures.

mod activity;
mod circles;
pub mod discovery;
pub mod fake;
mod family;
mod log;
mod process;
mod session;
mod shell;
mod spec;
mod steering;
pub mod stream;
mod telling;
mod tracking;
mod watcher;

pub use activity::Activity;
pub use circles::{normalize_error, LoopDetector, Repeated, ToolUsed};
pub use log::{read_log, LogKind, LogLine, LogPage};
pub use process::{ClaudeRunner, AS_TODAY, CANCEL_GRACE};
pub use session::{CancelReason, Canceller, RunHandle, RunOutcome, RunnerEvent};
pub use shell::{run_shell, Server, ShellOutcome};
pub use spec::{Attachment, Hidden, RunSpec, DEFAULT_LOOP_THRESHOLD};
pub use steering::{Message, Steering};
pub use tracking::UsageTracker;

/// Errors starting a run.
#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    /// The program could not be started.
    #[error("could not start {program}: {source}")]
    Spawn {
        /// Program path.
        program: String,
        /// Underlying error.
        source: std::io::Error,
    },
    /// A stdio pipe was not available.
    #[error("the {0} pipe of the child process is missing")]
    MissingPipe(&'static str),
    /// The fake runner has no script left.
    #[error("fake runner has no script queued")]
    NoScript,
}

/// Starts headless agent sessions. Must be called inside a Tokio runtime.
pub trait AgentRunner: Send + Sync + 'static {
    /// Starts a run and returns its event stream and canceller.
    fn start(&self, spec: RunSpec) -> Result<RunHandle, RunnerError>;
}
