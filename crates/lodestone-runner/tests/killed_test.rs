//! What happens to the programs Lodestone started when Lodestone itself is killed.
#![cfg(target_os = "linux")]

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use lodestone_runner::{run_shell, AgentRunner, ClaudeRunner, RunSpec};

/// The folder to work in, when this program was started by the test below.
const FOLDER: &str = "LODESTONE_TEST_FOLDER";
const LONG: Duration = Duration::from_secs(60);

/// Plays Lodestone: runs Claude Code and a project's command until it is killed. Alone it is no test.
#[tokio::test]
async fn a_lodestone_to_kill() {
    let Some(folder) = std::env::var_os(FOLDER) else {
        return;
    };
    let folder = Path::new(&folder);
    let runner = ClaudeRunner::new(folder.join("claude"));
    let run = runner.start(RunSpec::new(folder, "the prompt")).unwrap();
    let line = "sleep 61 & echo $! > check.pid; wait";
    let (_, _) = tokio::join!(run.wait(), run_shell(folder, line, &[], LONG));
}

async fn pid_in(file: &Path) -> String {
    for _ in 0..500 {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if text.ends_with('\n') {
            return text.trim().to_owned();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} was not written", file.display());
}

fn runs(pid: &str) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    !stat.is_empty() && !stat.contains(") Z ")
}

#[tokio::test]
async fn nothing_goes_on_after_lodestone_was_killed() {
    let dir = tempfile::tempdir().unwrap();
    // It ignores the polite signal, as a busy tool may.
    let script =
        "#!/bin/bash\ntrap '' TERM\nsleep 62 &\necho $! > helper.pid\necho $$ > claude.pid\nwait\n";
    common::write_program(&dir.path().join("claude"), script);
    let mut lodestone = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_lodestone_to_kill"])
        .env(FOLDER, dir.path())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut pids = Vec::new();
    for file in ["claude.pid", "helper.pid", "check.pid"] {
        pids.push(pid_in(&dir.path().join(file)).await);
    }
    assert!(pids.iter().all(|pid| runs(pid)));

    lodestone.kill().unwrap(); // SIGKILL: it cannot clean up
    lodestone.wait().unwrap();
    for _ in 0..150 {
        if !pids.iter().any(|pid| runs(pid)) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("still running: {pids:?}");
}
