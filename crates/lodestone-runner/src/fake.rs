//! A fake [`AgentRunner`] that replays recorded stream-json lines.
//!
//! The orchestrator's tests use it to exercise success, failure, loops,
//! budget stops and malformed output without spawning Claude Code.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::session::{drive, Canceller, DriveOptions, RunHandle, Terminator};
use crate::steering::Talk;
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

        let (writer, reader) = tokio::io::duplex(64 * 1024);
        let (input, said) = mpsc::unbounded_channel();
        let (steering, talk) = Talk::start(input, &spec);
        let session = FakeSession {
            writer,
            said,
            steerable: spec.steerable,
            waiting: Vec::new(),
        };
        let feeder = tokio::spawn(async move {
            // It fails when nobody reads any more.
            let _ = session.play(script).await;
        });

        let (tx, rx) = mpsc::channel(1024);
        let (canceller, cancel_rx) = Canceller::new();
        let opts = DriveOptions {
            log_path: spec.log_path.clone(),
            hidden: spec.hidden.clone(),
            loop_threshold: spec.loop_threshold,
            cost_before: spec.cost_before,
            grace: Duration::from_millis(50),
        };
        tokio::spawn(drive(
            reader,
            FakeTerminator { feeder },
            opts,
            tx,
            canceller.clone(),
            cancel_rx,
            talk,
        ));
        Ok(RunHandle {
            events: rx,
            canceller,
            steering,
        })
    }
}

/// A session that takes messages as the real one does (see decision D49).
struct FakeSession {
    writer: DuplexStream,
    said: mpsc::UnboundedReceiver<String>,
    steerable: bool,
    /// What was said and not read yet.
    waiting: Vec<Value>,
}

impl FakeSession {
    async fn play(mut self, script: FakeScript) -> std::io::Result<()> {
        if self.steerable {
            // The prompt is read at once.
            let prompt = self.said.recv().await.unwrap_or_default();
            self.take(&prompt);
            self.read_messages().await?;
        }
        for line in script.lines {
            if self.is_interrupted_within(script.delay).await {
                let usage = json!({"input_tokens": 3, "output_tokens": 2});
                let result = json!({"type": "result", "subtype": "error_during_execution",
                    "is_error": true, "usage": usage, "total_cost_usd": 0.004,
                    "errors": ["[ede_diagnostic] result_type=user"]});
                self.write(&result.to_string()).await?;
                // The messages that still wait start a new round.
                return self.last_rounds(script.delay).await;
            }
            self.write(&line).await?;
            if line.contains("tool_result") {
                self.read_messages().await?;
            }
        }
        self.last_rounds(script.delay).await
    }

    /// Waits before the next line. True when the session is told to stop meanwhile.
    async fn is_interrupted_within(&mut self, delay: Duration) -> bool {
        if delay.is_zero() {
            return false;
        }
        let wait = tokio::time::sleep(delay);
        tokio::pin!(wait);
        loop {
            tokio::select! {
                () = &mut wait => return false,
                Some(line) = self.said.recv() => {
                    if self.take(&line) {
                        return true;
                    }
                }
            }
        }
    }

    /// Takes in a line of stdin. True for an interrupt.
    fn take(&mut self, line: &str) -> bool {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if line["type"] == "control_request" {
            return true;
        }
        self.waiting.push(line);
        false
    }

    async fn read_messages(&mut self) -> std::io::Result<()> {
        for mut message in std::mem::take(&mut self.waiting) {
            message["isReplay"] = json!(true);
            self.write(&message.to_string()).await?;
        }
        Ok(())
    }

    /// Messages that were not read when the session was done get a round of their own.
    async fn last_rounds(&mut self, delay: Duration) -> std::io::Result<()> {
        while !self.waiting.is_empty() {
            tokio::time::sleep(delay).await;
            let init = json!({"type": "system", "subtype": "init", "session_id": "s"});
            self.write(&init.to_string()).await?;
            self.read_messages().await?;
            let usage = json!({"input_tokens": 10, "output_tokens": 5});
            let result = json!({"type": "result", "subtype": "success", "is_error": false,
                "result": "Done, with what you said.", "usage": usage, "total_cost_usd": 0.03});
            self.write(&result.to_string()).await?;
        }
        Ok(())
    }

    async fn write(&mut self, line: &str) -> std::io::Result<()> {
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.write_all(b"\n").await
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
