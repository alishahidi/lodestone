//! Runs a project's own commands, such as its tests, and leaves nothing behind.

use std::io;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::task::JoinSet;

use crate::family::{family, owns_port, Process};
use crate::process::{isolate_process_group, kill_each, kill_tree_now, signal_tree};
use crate::session::TailBuffer;
use crate::watcher::Watcher;

/// How many of the last lines are kept: enough for the end of a test run.
const MAX_LINES: usize = 120;
/// Longest part of a line that is kept. Some tools print a whole bundle on one line.
const MAX_LINE: usize = 400;
/// How long to wait for more output once the command has ended.
const DRAIN: Duration = Duration::from_secs(1);
/// How long a server has to end by itself when it is asked to.
const GRACE: Duration = Duration::from_secs(3);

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
    let started = Instant::now();
    let mut server = Server::start(folder, line, env)?;
    let ended = tokio::time::timeout(limit, server.child.wait()).await;
    let took = started.elapsed();
    // Helpers it left behind would go on, and can keep the output open for ever.
    server.end_group().await;
    let all_read = async { while server.readers.join_next().await.is_some() {} };
    let _ = tokio::time::timeout(DRAIN, all_read).await;
    let output = server.output();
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

/// A command that goes on until it is stopped, such as a project's dev server. Dropped, it ends too, with everything it
/// started, and also when Lodestone itself is killed.
#[derive(Debug)]
pub struct Server {
    // Dropped first: once the child is gone, nobody knows what it started.
    group: Group,
    child: Child,
    watcher: Option<Watcher>,
    tail: Arc<Mutex<TailBuffer>>,
    readers: JoinSet<()>,
}

impl Server {
    /// Starts one line of the system's shell in `folder`, without input.
    pub fn start(folder: &Path, line: &str, env: &[(&str, &str)]) -> io::Result<Self> {
        let mut command = shell(line);
        command
            .current_dir(folder)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        isolate_process_group(&mut command);
        let mut child = command.spawn()?;
        let group = Group(child.id());
        let watcher = Watcher::of(child.id());
        let tail = Arc::new(Mutex::new(TailBuffer::new(MAX_LINES)));
        let mut readers = JoinSet::new();
        if let Some(stdout) = child.stdout.take() {
            readers.spawn(collect(stdout, Arc::clone(&tail)));
        }
        if let Some(stderr) = child.stderr.take() {
            readers.spawn(collect(stderr, Arc::clone(&tail)));
        }
        Ok(Self {
            child,
            group,
            watcher,
            tail,
            readers,
        })
    }

    /// The last lines it printed so far, errors included.
    pub fn output(&self) -> String {
        let tail = self.tail.lock();
        tail.unwrap_or_else(PoisonError::into_inner).joined()
    }

    /// Whether it ended by itself.
    pub fn has_ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Whether this command, and nobody else, listens on a port of this computer. `None` when the system does not tell.
    pub fn owns_port(&self, port: u16) -> Option<bool> {
        owns_port(self.group.0?, port)
    }

    /// Asks it to end, and ends it with everything it started when it does not.
    pub async fn stop(mut self) {
        // Looked up while it is there: nobody knows afterwards who started them.
        let all: Vec<Process> = self.group.0.map(family).unwrap_or_default();
        if let Some(pid) = self.group.0 {
            signal_tree(pid, false).await;
        }
        let _ = tokio::time::timeout(GRACE, self.child.wait()).await;
        self.end_group().await;
        kill_each(&all);
    }

    async fn end_group(&mut self) {
        if let Some(pid) = self.group.0.take() {
            signal_tree(pid, true).await;
        }
        if let Some(watcher) = self.watcher.take() {
            watcher.release();
        }
    }
}

/// Ends the command's processes when nobody waits for it any more.
#[derive(Debug)]
struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            let all = family(pid);
            kill_tree_now(pid);
            kill_each(&all);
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
    lodestone_env::as_the_user_has_it(command.as_std_mut());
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

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_helper_with_a_group_of_its_own_ends_too() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let line = "setsid sleep 60 & echo $! > pid; wait";
        for drops in [false, true] {
            let server = Server::start(dir.path(), line, &[]).unwrap();
            let pid = pid_in(&file).await;
            // It leaves the group a moment after it began.
            tokio::time::sleep(Duration::from_millis(200)).await;
            if drops {
                drop(server);
            } else {
                server.stop().await;
            }
            assert!(is_gone(&pid).await);
            std::fs::remove_file(&file).unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_port_belongs_to_the_command_that_listens_on_it() {
        let dir = tempfile::tempdir().unwrap();
        let own = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server::start(dir.path(), "sleep 60", &[]).unwrap();
        let port = own.local_addr().unwrap().port();
        assert_eq!(server.owns_port(port), Some(false), "it is ours, not its");
        drop(own);
        assert_eq!(server.owns_port(port), Some(false), "nobody listens");
        server.stop().await;
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_server_goes_on_until_it_is_stopped_or_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        // It does not listen when it is asked to end, and has a helper.
        let line = "trap '' TERM; echo ready; sleep 60 & echo $! > pid; wait; sleep 60";
        let mut server = Server::start(dir.path(), line, &[]).unwrap();
        let pid = pid_in(&file).await;
        assert!(!server.has_ended());
        // Written before the id, but read by a task of its own.
        for _ in 0..200 {
            if server.output().contains("ready") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(server.output().contains("ready"));
        server.stop().await;
        assert!(is_gone(&pid).await);

        std::fs::remove_file(&file).unwrap();
        let server = Server::start(dir.path(), line, &[]).unwrap();
        let pid = pid_in(&file).await;
        drop(server);
        assert!(is_gone(&pid).await);
    }
}
