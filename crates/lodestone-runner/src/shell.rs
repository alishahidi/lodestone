//! Runs a project's own commands, such as its tests, and leaves nothing behind.

use std::io;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

use crate::process::{isolate_process_group, kill_tree_now, signal_tree};
use crate::session::TailBuffer;
use crate::watcher::Watcher;

/// How many of the last lines are kept: enough for the end of a test run.
const MAX_LINES: usize = 120;
/// Longest part of a line that is kept. Some tools print a whole bundle on one line.
const MAX_LINE: usize = 400;
/// How long to wait for more output once the command has ended.
const DRAIN: Duration = Duration::from_secs(1);

/// How a command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellOutcome {
    /// Its exit code. `None` when it was stopped, by a signal or because its time was over.
    pub code: Option<i32>,
    /// True when it was stopped because its time was over.
    pub timed_out: bool,
    /// The last lines it printed, errors included.
    pub output: String,
    /// How long it took.
    pub took: Duration,
}

/// Runs one line of the system's shell in `folder`, without input, for at most `limit`. Everything
/// it started ends with it, also when the returned future is dropped.
pub async fn run_shell(
    folder: &Path,
    line: &str,
    env: &[(&str, &str)],
    limit: Duration,
) -> io::Result<ShellOutcome> {
    let mut command = shell(line);
    command
        .current_dir(folder)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    isolate_process_group(&mut command);
    let started = Instant::now();
    let mut child = command.spawn()?;
    let mut group = Group(child.id());
    let watcher = Watcher::of(child.id());
    let tail = Arc::new(Mutex::new(TailBuffer::new(MAX_LINES)));
    let mut readers = tokio::task::JoinSet::new();
    if let Some(stdout) = child.stdout.take() {
        readers.spawn(collect(stdout, Arc::clone(&tail)));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.spawn(collect(stderr, Arc::clone(&tail)));
    }

    let ended = tokio::time::timeout(limit, child.wait()).await;
    let took = started.elapsed();
    // Helpers it left behind would go on, and can keep the output open for ever.
    if let Some(pid) = group.0.take() {
        signal_tree(pid, true).await;
    }
    if let Some(watcher) = watcher {
        watcher.release();
    }
    let all_read = async { while readers.join_next().await.is_some() {} };
    let _ = tokio::time::timeout(DRAIN, all_read).await;
    let output = tail.lock().unwrap_or_else(PoisonError::into_inner).joined();
    let timed_out = ended.is_err();
    let code = match ended {
        Ok(status) => status?.code(),
        Err(_) => None,
    };
    Ok(ShellOutcome {
        code,
        timed_out,
        output,
        took,
    })
}

/// Ends the command's processes when nobody waits for it any more.
struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            kill_tree_now(pid);
        }
    }
}

async fn collect(stream: impl AsyncRead + Unpin, tail: Arc<Mutex<TailBuffer>>) {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    while reader
        .read_until(b'\n', &mut line)
        .await
        .is_ok_and(|n| n > 0)
    {
        let text = String::from_utf8_lossy(&line);
        let kept: String = text.trim_end().chars().take(MAX_LINE).collect();
        tail.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(kept);
        line.clear();
    }
}

#[cfg(unix)]
fn shell(line: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", line]);
    command
}

#[cfg(windows)]
fn shell(line: &str) -> Command {
    let mut command = Command::new("cmd");
    command.args(["/C", line]);
    command
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    async fn run(line: &str, limit: Duration) -> ShellOutcome {
        let dir = tempfile::tempdir().expect("the test can be set up");
        run_shell(dir.path(), line, &[("CI", "1")], limit)
            .await
            .expect("the shell starts")
    }

    #[tokio::test]
    async fn a_command_tells_how_it_ended_and_what_it_printed() {
        let long = Duration::from_secs(20);
        let done = run("echo out; echo \"ci $CI\" >&2; exit 3", long).await;
        assert_eq!((done.code, done.timed_out), (Some(3), false));
        assert!(done.output.contains("out") && done.output.contains("ci 1"));
        let much = run("seq 1 5000; head -c 100000 /dev/zero | tr '\\0' x", long).await;
        assert_eq!(much.output.lines().count(), MAX_LINES);
        assert!(much.output.contains("5000"));
        assert!(much.output.len() < 2000);
    }

    /// The process id a command wrote to `file`, once it is there.
    async fn pid_in(file: &Path) -> String {
        for _ in 0..200 {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            if text.ends_with('\n') {
                return text.trim().to_owned();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the command did not start");
    }

    async fn is_gone(pid: &str) -> bool {
        for _ in 0..100 {
            let status = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            if status.is_empty() || status.contains(") Z ") {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn nothing_it_started_outlives_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let helper = "sleep 60 & echo $! > pid";

        // It ends by itself, its helper does not.
        let long = Duration::from_secs(20);
        let done = run_shell(dir.path(), helper, &[], long).await.unwrap();
        assert_eq!(done.code, Some(0));
        assert!(done.took < Duration::from_secs(10));
        assert!(is_gone(&pid_in(&file).await).await);

        // Its time is over.
        std::fs::remove_file(&file).unwrap();
        let line = format!("{helper}; wait");
        let short = Duration::from_millis(300);
        let done = run_shell(dir.path(), &line, &[], short).await.unwrap();
        assert_eq!((done.code, done.timed_out), (None, true));
        assert!(is_gone(&pid_in(&file).await).await);

        // Nobody waits for it any more.
        std::fs::remove_file(&file).unwrap();
        let pid = tokio::select! {
            _ = run_shell(dir.path(), &line, &[], long) => panic!("it ended"),
            pid = pid_in(&file) => pid,
        };
        assert!(is_gone(&pid).await);
    }
}
