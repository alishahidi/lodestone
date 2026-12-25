//! The real runner: spawns `claude` in its own process group.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::family::Process;
use crate::session::{drive, Canceller, DriveOptions, RunHandle, TailBuffer, Terminator};
use crate::steering::Talk;
use crate::watcher::Watcher;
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

    /// The command for a session that the user has in this terminal. See [`RunSpec::to_terminal_args`].
    pub fn by_hand(&self, spec: &RunSpec, session: &str) -> std::process::Command {
        let mut cmd = std::process::Command::new(&self.program);
        lodestone_env::as_the_user_has_it(&mut cmd);
        cmd.args(spec.to_terminal_args(session))
            .current_dir(&spec.cwd)
            .envs(spec.env.iter().map(|(k, v)| (k, v)))
            .envs(AS_TODAY);
        if let Some(path) = path_with_program_dir(&self.program) {
            cmd.env("PATH", path);
        }
        cmd
    }

    /// Builds the command for a spec.
    fn command(&self, spec: &RunSpec) -> Command {
        let mut cmd = Command::new(&self.program);
        lodestone_env::as_the_user_has_it(cmd.as_std_mut());
        cmd.args(spec.to_args())
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(path) = path_with_program_dir(&self.program) {
            cmd.env("PATH", path);
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        cmd.envs(AS_TODAY);
        // A session that waits for its subagents ends when all work is done. In the background they
        // still change files when it has said its last word, and a pause cannot wait for them.
        cmd.env("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1");
        isolate_process_group(&mut cmd);
        cmd
    }
}

/// Asks for Claude Code with its hooks. With the first one set to 1, which `--bare` does, it asks no guard (seen with
/// 2.1.358), and the person can have set it for something else. `--bare` is to become the default of `-p` one day.
pub const AS_TODAY: [(&str, &str); 2] =
    [("CLAUDE_CODE_SIMPLE", "0"), ("CLAUDE_CODE_SAFE_MODE", "0")];

/// The user's `PATH` with the program's own folder added at the end. A `claude` installed with npm is a
/// script that needs `node`, which sits next to it but not on a desktop app's `PATH`.
pub(crate) fn path_with_program_dir(program: &Path) -> Option<OsString> {
    let dir = program.parent().filter(|d| d.is_absolute())?;
    let path = lodestone_env::var_of_the_user("PATH").unwrap_or_default();
    std::env::join_paths(std::env::split_paths(&path).chain([dir.to_path_buf()])).ok()
}

#[cfg(unix)]
pub(crate) fn isolate_process_group(cmd: &mut Command) {
    // New process group with the child as leader, so cancel reaches every
    // process Claude Code started.
    cmd.process_group(0);
}

#[cfg(windows)]
pub(crate) fn isolate_process_group(cmd: &mut Command) {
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

        // Everything goes in from a task of its own: a program that does not read must not hold up
        // the one that reads its output. Stdin closes with the last sender.
        let (input, mut lines) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(text) = lines.recv().await {
                if let Err(e) = stdin.write_all(text.as_bytes()).await {
                    tracing::warn!(error = %e, "failed to write to claude");
                    return;
                }
            }
        });
        let (steering, talk) = Talk::start(input, &spec);

        let tail = Arc::new(Mutex::new(TailBuffer::new(50)));
        let tail_w = Arc::clone(&tail);
        let stderr_reader = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut line = Vec::new();
            while reader
                .read_until(b'\n', &mut line)
                .await
                .is_ok_and(|n| n > 0)
            {
                if let Ok(mut t) = tail_w.lock() {
                    t.push(String::from_utf8_lossy(&line).trim_end().to_owned());
                }
                line.clear();
            }
        });

        let (tx, rx) = mpsc::channel(1024);
        let (canceller, cancel_rx) = Canceller::new();
        let opts = DriveOptions {
            log_path: spec.log_path.clone(),
            hidden: spec.hidden.clone(),
            loop_threshold: spec.loop_threshold,
            cost_before: spec.cost_before,
            grace: self.grace,
        };
        let term = ProcessTerminator {
            watcher: Watcher::of(child.id()),
            group: child.id(),
            child,
            tail,
            stderr_reader,
        };
        let c = canceller.clone();
        tokio::spawn(drive(stdout, term, opts, tx, c, cancel_rx, talk));
        Ok(RunHandle {
            events: rx,
            canceller,
            steering,
        })
    }
}

struct ProcessTerminator {
    child: Child,
    /// The child's process group. Kept, because helpers can outlive the child.
    group: Option<u32>,
    /// Ends the group when nobody drives the run any more.
    watcher: Option<Watcher>,
    tail: Arc<Mutex<TailBuffer>>,
    stderr_reader: JoinHandle<()>,
}

impl Terminator for ProcessTerminator {
    async fn terminate(&mut self) {
        if let Some(pid) = self.group {
            signal_tree(pid, false).await;
        }
    }

    async fn kill(&mut self) {
        if let Some(pid) = self.group {
            signal_tree(pid, true).await;
        }
        let _ = self.child.start_kill();
        if let Some(watcher) = self.watcher.take() {
            watcher.release();
        }
    }

    async fn wait(&mut self) -> Option<i32> {
        self.child.wait().await.ok().and_then(|s| s.code())
    }

    async fn stderr_tail(&mut self) -> String {
        // The last lines can still be on their way when the process is gone.
        let _ = tokio::time::timeout(Duration::from_millis(500), &mut self.stderr_reader).await;
        self.tail.lock().map(|t| t.joined()).unwrap_or_default()
    }
}

/// Kills the whole process tree rooted at `pid` and waits for that, for a `drop`, which cannot be
/// async.
pub(crate) fn kill_tree_now(pid: u32) {
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"]);
        c
    } else {
        let mut c = std::process::Command::new("kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        c
    };
    let status = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
    if let Err(e) = status {
        tracing::warn!(pid, error = %e, "failed to end a process group");
    }
}

/// Ends these processes when they are still there. For helpers that left the group of the program that started them.
pub(crate) fn kill_each(processes: &[Process]) {
    for process in processes.iter().filter(|p| p.is_there()) {
        let mut command = std::process::Command::new("kill");
        command.args(["-KILL", &process.id.to_string()]);
        let status = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
        if let Err(e) = status {
            tracing::warn!(pid = process.id, error = %e, "failed to end a process");
        }
    }
}

/// Signals the whole process tree rooted at `pid`.
#[cfg(unix)]
pub(crate) async fn signal_tree(pid: u32, force: bool) {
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
pub(crate) async fn signal_tree(pid: u32, force: bool) {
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
