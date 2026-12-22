//! Replays recorded stream-json fixtures through the fake runner.

#[cfg(unix)]
mod common;

use std::path::PathBuf;
use std::time::Duration;

use lodestone_domain::RunExitStatus;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::{AgentRunner, CancelReason, RunSpec, RunnerEvent};

fn fixture(name: &str) -> FakeScript {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    FakeScript::from_file(&path).expect("fixture exists")
}

async fn run(script: FakeScript) -> (Vec<RunnerEvent>, lodestone_runner::RunOutcome) {
    let runner = FakeRunner::new([script]);
    let handle = runner.start(RunSpec::new(".", "x")).expect("start");
    let mut events = Vec::new();
    let outcome = handle.wait_with(|e| events.push(e.clone())).await;
    (events, outcome)
}

fn tool_names(events: &[RunnerEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            RunnerEvent::Stream {
                event: StreamEvent::ToolUse { name, .. },
            } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn success_fixture() {
    let (events, out) = run(fixture("success.jsonl")).await;
    assert_eq!(out.exit_status, RunExitStatus::Success);
    assert_eq!(out.session_id.as_deref(), Some("sess-success"));
    assert_eq!(
        out.result_text.as_deref(),
        Some("Done: added the function.")
    );
    // Final totals come from the result event.
    assert_eq!(out.usage.output_tokens, 62);
    assert_eq!(out.usage.cache_read_tokens, 3000);
    assert!((out.usage.cost_usd - 0.0123).abs() < 1e-9);
    assert_eq!(out.num_turns, Some(3));
    assert_eq!(tool_names(&events), ["Read", "Edit"]);
    // Usage was reported live, before the result.
    let live = events
        .iter()
        .filter(|e| matches!(e, RunnerEvent::Usage { .. }))
        .count();
    assert!(live >= 3, "live usage updates: {live}");
}

#[tokio::test]
async fn failure_fixture() {
    let (_, out) = run(fixture("failure.jsonl")).await;
    assert_eq!(out.exit_status, RunExitStatus::Failed);
    assert_eq!(out.error.as_deref(), Some("API Error: overloaded"));
}

#[tokio::test]
async fn loop_fixture_is_cancelled() {
    let (events, out) = run(fixture("loop.jsonl")).await;
    assert_eq!(out.exit_status, RunExitStatus::LoopDetected);
    assert_eq!(
        out.error.as_deref(),
        Some("Stopped: the same error came back 3 times: \"Error: test failed at src/lib.rs:12:5 (took 0.40s)\"")
    );
    let circles = RunnerEvent::Circles {
        error: "Error: test failed at src/lib.rs:12:5 (took 0.40s)".into(),
        count: 3,
        first_call: "t1".into(),
    };
    let told: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, RunnerEvent::Circles { .. }))
        .collect();
    assert_eq!(told, [&circles]);
    // Stopped at the third identical error: the fourth call never ran.
    assert!(tool_names(&events).len() <= 3);
}

#[tokio::test]
async fn loop_detection_can_be_disabled() {
    let runner = FakeRunner::new([fixture("loop.jsonl")]);
    let mut spec = RunSpec::new(".", "x");
    spec.loop_threshold = None;
    let out = runner.start(spec).unwrap().wait().await;
    assert_eq!(out.exit_status, RunExitStatus::Success);
}

#[tokio::test]
async fn budget_stop_cancels_mid_run() {
    let runner = FakeRunner::new([fixture("budget.jsonl").with_delay(Duration::from_millis(5))]);
    let handle = runner.start(RunSpec::new(".", "x")).unwrap();
    let canceller = handle.canceller.clone();
    let mut max_seen = 0;
    let out = handle
        .wait_with(|e| {
            if let RunnerEvent::Usage { usage } = e {
                max_seen = max_seen.max(usage.input_tokens + usage.output_tokens);
                // Each message costs 2,000 tokens; stop past 5,000.
                if usage.input_tokens + usage.output_tokens > 5_000 {
                    canceller.cancel(CancelReason::BudgetStop);
                }
            }
        })
        .await;
    assert_eq!(out.exit_status, RunExitStatus::BudgetStopped);
    assert!(max_seen < 20_000, "run should stop well before the end");
}

#[tokio::test]
async fn malformed_lines_are_not_fatal() {
    let (events, out) = run(fixture("malformed.jsonl")).await;
    assert_eq!(out.exit_status, RunExitStatus::Success);
    assert_eq!(out.result_text.as_deref(), Some("still works"));
    let warnings = events
        .iter()
        .filter(|e| matches!(e, RunnerEvent::Warning { .. }))
        .count();
    assert_eq!(warnings, 1);
    assert!(events.iter().any(|e| matches!(
        e,
        RunnerEvent::Stream { event: StreamEvent::Other { kind } } if kind == "brand_new_event"
    )));
}

#[tokio::test]
async fn real_recordings_parse() {
    let (events, out) = run(fixture("real_tool_use.jsonl")).await;
    assert_eq!(out.exit_status, RunExitStatus::Success);
    assert_eq!(out.result_text.as_deref(), Some("pineapple"));
    assert_eq!(out.usage.output_tokens, 164);
    assert_eq!(tool_names(&events), ["Read", "Read"]);
    assert!(events.iter().any(|e| matches!(
        e,
        RunnerEvent::Stream {
            event: StreamEvent::ToolResult { is_error: true, .. }
        }
    )));

    let (_, out) = run(fixture("real_max_turns.jsonl")).await;
    assert_eq!(out.exit_status, RunExitStatus::MaxTurns);
    assert_eq!(
        out.error.as_deref(),
        Some("Reached maximum number of turns (1)")
    );
}

#[tokio::test]
async fn raw_stream_is_logged() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("runs").join("r1.jsonl");
    let runner = FakeRunner::new([fixture("success.jsonl")]);
    let mut spec = RunSpec::new(".", "x");
    spec.log_path = Some(log.clone());
    runner.start(spec).unwrap().wait().await;
    let text = std::fs::read_to_string(&log).unwrap();
    assert_eq!(text.lines().count(), 7);
}

#[tokio::test]
async fn user_cancel() {
    let runner = FakeRunner::new([fixture("budget.jsonl").with_delay(Duration::from_millis(20))]);
    let handle = runner.start(RunSpec::new(".", "x")).unwrap();
    handle.canceller.cancel(CancelReason::User);
    let out = handle.wait().await;
    assert_eq!(out.exit_status, RunExitStatus::Cancelled);
    assert_eq!(runner.specs().len(), 1);
}

#[tokio::test]
async fn no_script_is_an_error() {
    let runner = FakeRunner::default();
    assert!(runner.start(RunSpec::new(".", "x")).is_err());
}

/// Runs a shell script standing in for `claude` and checks that cancel
/// kills the whole process group, including grandchildren.
#[cfg(unix)]
#[tokio::test]
async fn real_process_cancel_kills_group() {
    use lodestone_runner::ClaudeRunner;

    let dir = tempfile::tempdir().unwrap();
    let pidfile = dir.path().join("grandchild.pid");
    let script = dir.path().join("fake-claude");
    common::write_program(
        &script,
        &format!(
            "#!/bin/sh\ncat > /dev/null\n\
             sleep 300 &\necho $! > {pid}\n\
             echo '{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"real\"}}'\nwait\n",
            pid = pidfile.display()
        ),
    );

    let runner = ClaudeRunner::new(&script).with_grace(Duration::from_millis(500));
    let mut spec = RunSpec::new(dir.path(), "prompt on stdin");
    spec.setting_sources.clear();
    let handle = runner.start(spec).unwrap();
    let canceller = handle.canceller.clone();
    let out = tokio::time::timeout(
        Duration::from_secs(20),
        handle.wait_with(|e| {
            if matches!(
                e,
                RunnerEvent::Stream {
                    event: StreamEvent::Init { .. }
                }
            ) {
                canceller.cancel(CancelReason::User);
            }
        }),
    )
    .await
    .expect("cancel finishes the run");
    assert_eq!(out.exit_status, RunExitStatus::Cancelled);
    assert_eq!(out.session_id.as_deref(), Some("real"));

    // The grandchild `sleep` must be gone too.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let pid = std::fs::read_to_string(&pidfile).unwrap();
    let alive = std::process::Command::new("kill")
        .args(["-0", pid.trim()])
        .status()
        .unwrap()
        .success();
    assert!(!alive, "grandchild {pid} survived cancel");
}

#[cfg(unix)]
#[tokio::test]
async fn real_process_without_result_reports_stderr() {
    use lodestone_runner::ClaudeRunner;

    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("fake-claude");
    common::write_program(&script, "#!/bin/sh\necho 'not signed in' >&2\nexit 3\n");
    let out = ClaudeRunner::new(&script)
        .start(RunSpec::new(dir.path(), "x"))
        .unwrap()
        .wait()
        .await;
    assert_eq!(out.exit_status, RunExitStatus::Failed);
    assert_eq!(out.exit_code, Some(3));
    let err = out.error.unwrap();
    assert!(
        err.contains("code 3") && err.contains("not signed in"),
        "{err}"
    );
}

/// Real Claude Code run (spends a few tokens). Run with:
/// `cargo test -p lodestone-runner --test fixtures_test -- --ignored real_claude_hello`
#[tokio::test]
#[ignore = "needs a signed-in claude CLI and spends tokens"]
async fn real_claude_hello() {
    use lodestone_runner::discovery::find_claude;
    use lodestone_runner::ClaudeRunner;

    let claude = find_claude(None).expect("claude is installed");
    let dir = tempfile::tempdir().unwrap();
    let mut spec = RunSpec::new(dir.path(), "Reply with exactly the single word: hello");
    spec.model = Some("haiku".into());
    spec.max_turns = Some(1);
    spec.log_path = Some(dir.path().join("run.jsonl"));
    let mut live_usage = 0;
    let out = ClaudeRunner::new(claude)
        .start(spec)
        .unwrap()
        .wait_with(|e| {
            if matches!(e, RunnerEvent::Usage { .. }) {
                live_usage += 1;
            }
        })
        .await;
    assert_eq!(out.exit_status, RunExitStatus::Success, "{:?}", out.error);
    assert!(out
        .result_text
        .unwrap_or_default()
        .to_lowercase()
        .contains("hello"));
    assert!(out.session_id.is_some());
    assert!(out.usage.output_tokens > 0);
    assert!(live_usage >= 1);
    eprintln!("usage: {:?}", out.usage);
}

#[tokio::test]
async fn a_run_that_was_done_at_the_limit_keeps_its_success() {
    let mut script = fixture("budget.jsonl").with_delay(std::time::Duration::from_millis(5));
    // The process is still there when the limit is noticed.
    script.lines.extend(vec![String::new(); 40]);
    let handle = FakeRunner::new([script])
        .start(RunSpec::new(".", "x"))
        .unwrap();
    let canceller = handle.canceller.clone();
    let out = handle
        .wait_with(|e| {
            // The totals of the result are the first that have a cost.
            if matches!(e, RunnerEvent::Usage { usage } if usage.cost_usd > 0.0) {
                canceller.cancel(CancelReason::BudgetStop);
            }
        })
        .await;
    assert_eq!(out.exit_status, RunExitStatus::Success);
    assert_eq!(out.result_text.as_deref(), Some("done"));
}
