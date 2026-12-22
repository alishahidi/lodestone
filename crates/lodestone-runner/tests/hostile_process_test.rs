//! How a run copes with programs that misbehave: helpers that stay behind,
//! output that is not UTF-8, and pipes that close early or never.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lodestone_domain::RunExitStatus;
use lodestone_runner::{AgentRunner, CancelReason, ClaudeRunner, RunHandle, RunOutcome, RunSpec};

const RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"done","num_turns":1,"usage":{"input_tokens":5,"output_tokens":7},"total_cost_usd":0.5}"#;

/// A folder with a fake `claude` in it. Its script reads the prompt, then runs `body`.
struct FakeClaude {
    dir: tempfile::TempDir,
}

impl FakeClaude {
    fn new(body: &str) -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let fake = Self { dir };
        fake.write(
            "claude",
            &format!("#!/bin/bash\ncat > prompt.txt\n{body}\n"),
        );
        fake
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::write(&path, text).expect("the test can be set up");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the test can be set up");
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn start(&self) -> RunHandle {
        ClaudeRunner::new(self.path("claude"))
            .with_grace(Duration::from_millis(300))
            .start(RunSpec::new(self.dir.path(), "the prompt"))
            .expect("the test can be set up")
    }

    async fn run(&self) -> RunOutcome {
        tokio::time::timeout(Duration::from_secs(8), self.start().wait())
            .await
            .expect("the run ends by itself")
    }

    /// Whether the process that wrote its id to `helper.pid` is gone, now or within a second.
    async fn helper_is_gone(&self) -> bool {
        let pid = std::fs::read_to_string(self.path("helper.pid")).expect("the test can be set up");
        let pid = pid.trim();
        for _ in 0..20 {
            if !is_running(pid) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let _ = std::process::Command::new("kill")
            .args(["-9", pid])
            .status();
        false
    }
}

/// A dead process that nobody has collected yet (a zombie) does not count as running.
fn is_running(pid: &str) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .expect("the test can be set up");
    let state = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    !state.is_empty() && !state.starts_with('Z')
}

#[tokio::test]
async fn the_prompt_arrives_on_stdin() {
    let fake = FakeClaude::new(&format!("echo '{RESULT}'"));
    assert_eq!(fake.run().await.exit_status, RunExitStatus::Success);
    let prompt = std::fs::read_to_string(fake.path("prompt.txt")).unwrap();
    assert_eq!(prompt, "the prompt");
}

#[tokio::test]
async fn bytes_that_are_not_utf8_lose_nothing() {
    let fake = FakeClaude::new(&format!(
        r#"printf '{{"type":"x","v":"\xff\xfe"}}\n'
        printf 'bad \xff\n' >&2
        sleep 0.2
        echo 'the real reason' >&2
        echo '{RESULT}'"#
    ));
    let out = fake.run().await;
    assert_eq!(out.exit_status, RunExitStatus::Success, "{:?}", out.error);
    assert_eq!(out.result_text.as_deref(), Some("done"));
    assert!(out.stderr_tail.contains("the real reason"));
}

#[tokio::test]
async fn a_helper_that_holds_stdout_does_not_hang_the_run() {
    let fake = FakeClaude::new(&format!(
        "sleep 60 & echo $! > helper.pid\necho '{RESULT}'\nexit 0"
    ));
    assert_eq!(fake.run().await.result_text.as_deref(), Some("done"));
    assert!(fake.helper_is_gone().await);
}

#[tokio::test]
async fn a_helper_in_its_own_session_does_not_hang_the_run() {
    let fake = FakeClaude::new(&format!(
        "setsid bash -c 'echo $$ > helper.pid; exec sleep 5' &\nsleep 0.2\necho '{RESULT}'\nexit 0"
    ));
    let start = Instant::now();
    assert_eq!(fake.run().await.result_text.as_deref(), Some("done"));
    assert!(start.elapsed() < Duration::from_secs(4));
}

#[tokio::test]
async fn nothing_stays_behind_after_a_success() {
    let fake = FakeClaude::new(&format!(
        "sleep 60 >/dev/null 2>&1 </dev/null & echo $! > helper.pid\necho '{RESULT}'"
    ));
    assert_eq!(fake.run().await.exit_status, RunExitStatus::Success);
    assert!(fake.helper_is_gone().await);
}

#[tokio::test]
async fn cancel_ends_a_helper_that_ignores_it() {
    let fake = FakeClaude::new(
        r#"bash -c 'trap "" TERM; echo $$ > helper.pid; while :; do sleep 0.1; done' >/dev/null 2>&1 </dev/null &
        sleep 0.3
        echo '{"type":"system","subtype":"init"}'
        wait"#,
    );
    let handle = fake.start();
    let canceller = handle.canceller.clone();
    let out = handle
        .wait_with(move |_| canceller.cancel(CancelReason::User))
        .await;
    assert_eq!(out.exit_status, RunExitStatus::Cancelled);
    assert!(fake.helper_is_gone().await);
}

#[tokio::test]
async fn cancel_kills_a_program_that_ignores_it() {
    let fake = FakeClaude::new(
        r#"trap "" TERM
        echo $$ > helper.pid
        echo '{"type":"system","subtype":"init"}'
        while :; do sleep 0.1; done"#,
    );
    let handle = fake.start();
    let canceller = handle.canceller.clone();
    let start = Instant::now();
    let out = handle
        .wait_with(move |_| canceller.cancel(CancelReason::User))
        .await;
    assert_eq!(out.exit_status, RunExitStatus::Cancelled);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(fake.helper_is_gone().await);
}

#[tokio::test]
async fn cancel_works_after_stdout_closed() {
    let fake = FakeClaude::new("exec >&-\nsleep 60 & echo $! > helper.pid\nwait");
    let handle = fake.start();
    let canceller = handle.canceller.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel(CancelReason::User);
    });
    let start = Instant::now();
    assert_eq!(handle.wait().await.exit_status, RunExitStatus::Cancelled);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(fake.helper_is_gone().await);
}

#[tokio::test]
async fn the_reason_in_the_result_reaches_the_user() {
    let fake = FakeClaude::new(
        r#"echo '{"type":"result","subtype":"success","is_error":true,"result":"Invalid API key. Please run /login"}'
        exit 1"#,
    );
    let error = fake.run().await.error.unwrap();
    assert!(error.contains("/login"), "{error}");
}

#[tokio::test]
async fn a_result_without_usage_keeps_the_live_count() {
    let fake = FakeClaude::new(
        r#"echo '{"type":"assistant","message":{"id":"m","content":[],"usage":{"input_tokens":9000,"output_tokens":100}}}'
        echo '{"type":"result","subtype":"error_during_execution","is_error":true}'"#,
    );
    assert_eq!(fake.run().await.usage.input_tokens, 9000);
}

/// npm installs start with `#!/usr/bin/env node`, and a desktop app's PATH has no node.
#[tokio::test]
async fn an_interpreter_next_to_claude_is_found() {
    let fake = FakeClaude::new("");
    fake.write(
        "node-fake",
        &format!("#!/bin/bash\ncat >/dev/null\necho '{RESULT}'\n"),
    );
    fake.write("claude", "#!/usr/bin/env node-fake\n");
    assert_eq!(fake.run().await.exit_status, RunExitStatus::Success);
}
