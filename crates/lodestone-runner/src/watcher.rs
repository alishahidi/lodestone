//! Ends the programs of a run when Lodestone itself is killed and cannot do it.
//!
//! A small shell waits at a pipe that only Lodestone holds. However Lodestone ends, the system
//! closes the pipe, and the shell then ends the process group. It is no daemon: it lives as long
//! as the run. Windows has none yet.

use std::io::Write;
use std::process::Stdio;

use tokio::process::{Child, Command};

use crate::process::isolate_process_group;

/// A line at the pipe means that all is well. Its end without a line means that Lodestone is gone.
const SCRIPT: &str = r#"read -r _ || kill -s KILL -- "-$0""#;

/// Watches one process group. Dropped without [`Watcher::release`], it ends the group.
#[derive(Debug)]
pub(crate) struct Watcher {
    pipe: Option<std::fs::File>,
    _shell: Child,
}

impl Watcher {
    /// Watches the group that `leader` leads. Without a watcher a run still works, so a problem is
    /// only logged.
    #[cfg(unix)]
    pub(crate) fn of(leader: Option<u32>) -> Option<Self> {
        let leader = leader?;
        let mut command = Command::new("sh");
        command
            .args(["-c", SCRIPT, &leader.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // A signal for Lodestone's own group, such as Ctrl+C in a terminal, must not end it.
        isolate_process_group(&mut command);
        let started = command.spawn().and_then(|mut shell| {
            let pipe = shell.stdin.take().map(|p| p.into_owned_fd()).transpose()?;
            Ok(Self {
                pipe: pipe.map(Into::into),
                _shell: shell,
            })
        });
        started
            .inspect_err(|e| tracing::warn!(leader, error = %e, "a run is not watched"))
            .ok()
    }

    #[cfg(windows)]
    pub(crate) fn of(_leader: Option<u32>) -> Option<Self> {
        None
    }

    /// The group has ended by itself: there is nothing to end any more.
    pub(crate) fn release(mut self) {
        if let Some(mut pipe) = self.pipe.take() {
            let _ = pipe.write_all(b"\n");
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Whether a program is still there after a watcher of it was let go in this way.
    async fn survives(end: impl FnOnce(Watcher)) -> bool {
        let mut command = Command::new("sleep");
        command.arg("30").kill_on_drop(true);
        isolate_process_group(&mut command);
        let mut program = command.spawn().expect("sleep starts");
        end(Watcher::of(program.id()).expect("sh starts"));
        let ended = tokio::time::timeout(Duration::from_millis(500), program.wait()).await;
        ended.is_err()
    }

    #[tokio::test]
    async fn a_group_ends_with_its_watcher_unless_it_was_released() {
        assert!(!survives(drop).await);
        assert!(survives(Watcher::release).await);
    }
}
