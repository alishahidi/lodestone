//! The real runner: spawns `claude` in its own process group.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

use crate::session::{drive, Canceller, DriveOptions, RunHandle, TailBuffer, Terminator};
use crate::{AgentRunner, RunSpec, RunnerError};

/// Seconds between SIGTERM and SIGKILL on cancel.
pub const CANCEL_GRACE: Duration = Duration::from_secs(5);

/// Runs the local Claude Code CLI.
#[derive(Debug, Clone)]
pub struct ClaudeRunner {
    program: PathBuf,
    grace: Duration,
}

impl ClaudeRunner {
    /// A runner for the `claude` binary at `program`.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            grace: CANCEL_GRACE,
        }
    }

    /// Overrides the terminate→kill grace period (tests).
    pub fn with_grace(mut self, grace: Duration) -> Self {
        self.grace = grace;
        self
    }

    /// The binary this runner starts.
    pub fn program(&self) -> &PathBuf {
        &self.program
    }

    /// Builds the command for a spec.
    fn command(&self, spec: &RunSpec) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(spec.to_args())
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        isolate_process_group(&mut cmd);
        cmd
    }
}

#[cfg(unix)]
fn isolate_process_group(cmd: &mut Command) {
    // New process group with the child as leader, so cancel reaches every
    // process Claude Code started.
    cmd.process_group(0);
}

#[cfg(windows)]
fn isolate_process_group(cmd: &mut Command) {
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
}

impl AgentRunner for ClaudeRunner {
    fn start(&self, spec: RunSpec) -> Result<RunHandle, RunnerError> {
        let mut child = self
            .command(&spec)
            .spawn()
            .map_err(|source| RunnerError::Spawn {
                program: self.program.display().to_string(),
                source,
            })?;
        let stdout = child
            .stdout
            .take()
            .ok_or(RunnerError::MissingPipe("stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or(RunnerError::MissingPipe("stderr"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or(RunnerError::MissingPipe("stdin"))?;

        let prompt = spec.prompt.clone();
        tokio::spawn(async move {
            // Write the prompt, then close stdin so Claude Code starts.
            if let Err(e) = stdin.write_all(prompt.as_bytes()).await {
                tracing::warn!(error = %e, "failed to write prompt to claude");
            }
            drop(stdin);
        });

        let tail = Arc::new(Mutex::new(TailBuffer::new(50)));
        let tail_w = Arc::clone(&tail);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(mut t) = tail_w.lock() {
                    t.push(line);
                }
            }
        });

        let (tx, rx) = mpsc::channel(1024);
        let (canceller, cancel_rx) = Canceller::new();
        let opts = DriveOptions {
            log_path: spec.log_path.clone(),
            loop_threshold: spec.loop_threshold,
            grace: self.grace,
        };
        let term = ProcessTerminator { child, tail };
        let c = canceller.clone();
        tokio::spawn(drive(stdout, term, opts, tx, c, cancel_rx));
        Ok(RunHandle {
            events: rx,
            canceller,
        })
    }
}

struct ProcessTerminator {
    child: Child,
    tail: Arc<Mutex<TailBuffer>>,
}

impl Terminator for ProcessTerminator {
    async fn terminate(&mut self) {
        if let Some(pid) = self.child.id() {
            signal_tree(pid, false).await;
        }
    }

    async fn kill(&mut self) {
        if let Some(pid) = self.child.id() {
            signal_tree(pid, true).await;
        }
        let _ = self.child.start_kill();
    }

    async fn wait(&mut self) -> Option<i32> {
        match tokio::time::timeout(Duration::from_secs(10), self.child.wait()).await {
            Ok(Ok(status)) => status.code(),
            _ => {
                let _ = self.child.start_kill();
                None
            }
        }
    }

    fn stderr_tail(&self) -> String {
        self.tail.lock().map(|t| t.joined()).unwrap_or_default()
    }
}

/// Signals the whole process tree rooted at `pid`.
#[cfg(unix)]
async fn signal_tree(pid: u32, force: bool) {
    let sig = if force { "-KILL" } else { "-TERM" };
    // A negative pid addresses the process group (the child is its leader).
    let status = Command::new("kill")
        .args([sig, "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    if let Err(e) = status {
        tracing::warn!(pid, error = %e, "failed to signal process group");
    }
}

/// Ends the whole process tree rooted at `pid`.
#[cfg(windows)]
async fn signal_tree(pid: u32, force: bool) {
    let pid = pid.to_string();
    let mut args = vec!["/PID", pid.as_str(), "/T"];
    if force {
        args.push("/F");
    }
    let status = Command::new("taskkill")
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    if let Err(e) = status {
        tracing::warn!(pid, error = %e, "taskkill failed");
    }
}
