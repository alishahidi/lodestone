//! A fake [`AgentRunner`] that replays recorded stream-json lines.
//!
//! The orchestrator's tests use it to exercise success, failure, loops,
//! budget stops and malformed output without spawning Claude Code.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::session::{drive, Canceller, DriveOptions, RunHandle, Terminator};
use crate::{AgentRunner, RunSpec, RunnerError};

/// Hook called with the spec when a fake run starts.
pub type OnStart = Arc<dyn Fn(&RunSpec) + Send + Sync>;

/// One scripted run: the lines to emit, and the delay before each line.
#[derive(Clone)]
pub struct FakeScript {
    /// Stream lines, in order.
    pub lines: Vec<String>,
    /// Pause before each line.
    pub delay: Duration,
    /// Called when the run starts (e.g. to change files like Claude would).
    pub on_start: Option<OnStart>,
}

impl FakeScript {
    /// A script from fixture text (one JSON object per line).
    pub fn from_text(text: &str) -> Self {
        Self {
            lines: text.lines().map(str::to_owned).collect(),
            delay: Duration::ZERO,
            on_start: None,
        }
    }

    /// Loads a fixture file.
    pub fn from_file(path: &Path) -> std::io::Result<Self> {
        Ok(Self::from_text(&std::fs::read_to_string(path)?))
    }

    /// Sets the per-line delay.
    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Sets a hook run when the script starts.
    pub fn on_start(mut self, f: impl Fn(&RunSpec) + Send + Sync + 'static) -> Self {
        self.on_start = Some(Arc::new(f));
        self
    }
}

impl std::fmt::Debug for FakeScript {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeScript")
            .field("lines", &self.lines.len())
            .field("delay", &self.delay)
            .field("on_start", &self.on_start.is_some())
            .finish()
    }
}

/// Chooses the script for a run.
type Answer = Arc<dyn Fn(&RunSpec) -> FakeScript + Send + Sync>;

/// Replays queued scripts, one per `start` call, and records every spec.
#[derive(Clone, Default)]
pub struct FakeRunner {
    answer: Option<Answer>,
    scripts: Arc<Mutex<VecDeque<FakeScript>>>,
    specs: Arc<Mutex<Vec<RunSpec>>>,
}

impl FakeRunner {
    /// A runner that will replay `scripts` in order.
    pub fn new(scripts: impl IntoIterator<Item = FakeScript>) -> Self {
        Self {
            scripts: Arc::new(Mutex::new(scripts.into_iter().collect())),
            ..Self::default()
        }
    }

    /// A runner that chooses the script by the spec, for runs that start in no fixed order.
    pub fn answering(answer: impl Fn(&RunSpec) -> FakeScript + Send + Sync + 'static) -> Self {
        Self {
            answer: Some(Arc::new(answer)),
            ..Self::default()
        }
    }

    /// Queues another script.
    pub fn push(&self, script: FakeScript) {
        if let Ok(mut q) = self.scripts.lock() {
            q.push_back(script);
        }
    }

    /// Every spec passed to `start`, in order.
    pub fn specs(&self) -> Vec<RunSpec> {
        self.specs.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl std::fmt::Debug for FakeRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeRunner")
            .field("answer", &self.answer.is_some())
            .field("scripts", &self.scripts)
            .field("specs", &self.specs)
            .finish()
    }
}

impl AgentRunner for FakeRunner {
    fn start(&self, spec: RunSpec) -> Result<RunHandle, RunnerError> {
        let queued = || self.scripts.lock().ok().and_then(|mut q| q.pop_front());
        let script = match &self.answer {
            Some(answer) => answer(&spec),
            None => queued().ok_or(RunnerError::NoScript)?,
        };
        if let Ok(mut s) = self.specs.lock() {
            s.push(spec.clone());
        }
        if let Some(f) = &script.on_start {
            f(&spec);
        }

        let (mut writer, reader) = tokio::io::duplex(64 * 1024);
        let feeder = tokio::spawn(async move {
            for line in script.lines {
                if !script.delay.is_zero() {
                    tokio::time::sleep(script.delay).await;
                }
                if writer.write_all(line.as_bytes()).await.is_err()
                    || writer.write_all(b"\n").await.is_err()
                {
                    return;
                }
            }
        });

        let (tx, rx) = mpsc::channel(1024);
        let (canceller, cancel_rx) = Canceller::new();
        let opts = DriveOptions {
            log_path: spec.log_path.clone(),
            loop_threshold: spec.loop_threshold,
            grace: Duration::from_millis(50),
        };
        tokio::spawn(drive(
            reader,
            FakeTerminator { feeder },
            opts,
            tx,
            canceller.clone(),
            cancel_rx,
        ));
        Ok(RunHandle {
            events: rx,
            canceller,
        })
    }
}

struct FakeTerminator {
    feeder: JoinHandle<()>,
}

impl Terminator for FakeTerminator {
    async fn terminate(&mut self) {
        // Dropping the writer ends the stream, like a process exiting.
        self.feeder.abort();
    }

    async fn kill(&mut self) {
        self.feeder.abort();
    }

    async fn wait(&mut self) -> Option<i32> {
        match (&mut self.feeder).await {
            Ok(()) => Some(0),
            Err(_) => None,
        }
    }

    async fn stderr_tail(&mut self) -> String {
        String::new()
    }
}
