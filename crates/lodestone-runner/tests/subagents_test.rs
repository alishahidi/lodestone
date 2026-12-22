//! Sessions with subagents: when they end, how they are paused, what they use and what stops them.
//! The recordings are from Claude Code 2.1.356.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::RunExitStatus;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::{
    AgentRunner, CancelReason, Message, RunHandle, RunOutcome, RunSpec, RunnerEvent,
};
use serde_json::{json, Value};
use tokio::time::Instant;

fn recording(name: &str) -> FakeScript {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    FakeScript::from_file(&folder.join(name)).expect("the recording is there")
}

fn script(lines: &[Value]) -> FakeScript {
    let text: Vec<_> = lines.iter().map(Value::to_string).collect();
    FakeScript::from_text(&text.join("\n")).with_delay(Duration::from_millis(30))
}

fn start(script: FakeScript) -> RunHandle {
    let mut spec = RunSpec::new(".", "Set both numbers");
    spec.steerable = true;
    FakeRunner::new([script]).start(spec).expect("it starts")
}

async fn run(script: FakeScript, on_event: impl FnMut(&RunnerEvent)) -> RunOutcome {
    start(script).wait_with(on_event).await
}

/// A message with one tool call, of the session itself or of a subagent.
fn uses(id: &str, tool: &str, parent: Option<&str>) -> Value {
    let call = json!({"type": "tool_use", "id": id, "name": tool, "input": {}});
    let usage = json!({"input_tokens": 1, "output_tokens": 1});
    json!({"type": "assistant", "parent_tool_use_id": parent,
        "message": {"id": format!("m-{id}"), "content": [call], "usage": usage}})
}

fn gives(id: &str, parent: Option<&str>) -> Value {
    let result = json!({"type": "tool_result", "tool_use_id": id, "content": "x"});
    json!({"type": "user", "parent_tool_use_id": parent, "message": {"content": [result]}})
}

fn fails(id: &str, parent: Option<&str>, error: &str) -> Value {
    let mut line = gives(id, parent);
    line["message"]["content"][0]["is_error"] = json!(true);
    line["message"]["content"][0]["content"] = json!(error);
    line
}

fn ends() -> Value {
    json!({"type": "result", "subtype": "success", "is_error": false, "result": "Done.",
        "usage": {"input_tokens": 10, "output_tokens": 5}, "total_cost_usd": 0.02})
}

/// The id of the tool that starts or ends with this event.
fn tool(event: &RunnerEvent) -> Option<(&'static str, &str)> {
    let RunnerEvent::Stream { event } = event else {
        return None;
    };
    match event {
        StreamEvent::ToolUse { id, .. } => Some(("starts", id)),
        StreamEvent::ToolResult { tool_use_id, .. } => Some(("ends", tool_use_id)),
        _ => None,
    }
}

fn is_result(event: &RunnerEvent) -> bool {
    matches!(
        event,
        RunnerEvent::Stream {
            event: StreamEvent::Result(_)
        }
    )
}

#[tokio::test(start_paused = true)]
async fn a_session_is_not_over_while_its_subagents_work_in_the_background() {
    // Much more than 10 seconds pass between its first result and its next round.
    let script = recording("real_subagents_background.jsonl").with_delay(Duration::from_secs(5));
    let mut results = 0;
    let out = run(script, |e| results += u32::from(is_result(e))).await;
    assert_eq!(out.exit_status, RunExitStatus::Success, "{:?}", out.error);
    assert_eq!(results, 3);
    let answer = out.result_text.unwrap_or_default();
    assert!(answer.starts_with("Both subagents are done"), "{answer}");
}

/// How long a session goes on after its first result, when a line comes from it every `delay` and it
/// never gets to its next round.
async fn waits(delay: Duration) -> Duration {
    let mut script = recording("real_subagents_background.jsonl");
    let of = |what: &str| {
        let mut lines = script.lines.iter().enumerate();
        lines.rfind(|(_, l)| l.contains(what)).map(|(at, _)| at)
    };
    let last = of("tasks\": [{").expect("one still works");
    script.lines.truncate(last + 1);
    let mut from = Instant::now();
    let out = run(script.with_delay(delay), |e| {
        if is_result(e) {
            from = Instant::now();
        }
    });
    let out = out.await;
    assert_eq!(out.exit_status, RunExitStatus::Failed);
    let error = out.error.unwrap_or_default();
    assert_eq!(error, "Claude Code ended before its subagents were done.");
    from.elapsed()
}

#[tokio::test(start_paused = true)]
async fn subagents_are_waited_for_as_long_as_they_say_something() {
    let minutes = |n: u64| Duration::from_secs(n * 60);
    assert!(waits(minutes(10)).await > minutes(60));
    let silent = waits(minutes(60)).await;
    assert!(silent < minutes(16), "{silent:?}");
}

#[tokio::test(start_paused = true)]
async fn a_session_that_waits_for_its_subagents_can_be_paused() {
    let script = recording("real_subagents_background.jsonl").with_delay(Duration::from_secs(1));
    let handle = start(script);
    let steering = handle.steering.clone().expect("it takes messages");
    let mut results = 0;
    let out = handle.wait_with(|e| {
        if is_result(e) {
            results += 1;
            steering.pause();
        }
    });
    let out = out.await;
    assert_eq!(out.exit_status, RunExitStatus::Paused, "{:?}", out.error);
    assert_eq!(results, 1);
    assert!(out.session_id.is_some() && out.usage.cost_usd > 0.07);
}

#[tokio::test(start_paused = true)]
async fn a_session_that_waits_for_its_subagents_still_takes_messages() {
    let script = recording("real_subagents_background.jsonl").with_delay(Duration::from_secs(1));
    let handle = start(script);
    let steering = handle.steering.clone().expect("it takes messages");
    let mut heard = 0;
    let out = handle.wait_with(|e| {
        if is_result(e) {
            let text = "Also the README.".into();
            steering.say(Message {
                id: "m1".into(),
                text,
            });
        }
        heard += u32::from(matches!(e, RunnerEvent::Heard { .. }));
    });
    assert_eq!(out.await.exit_status, RunExitStatus::Success);
    assert_eq!(heard, 1);
}

#[tokio::test(start_paused = true)]
async fn a_limit_that_stops_subagents_does_not_leave_a_finished_session() {
    let script = recording("real_subagents_background.jsonl").with_delay(Duration::from_secs(1));
    let handle = start(script);
    let canceller = handle.canceller.clone();
    let out = handle.wait_with(|e| {
        if is_result(e) {
            canceller.cancel(CancelReason::BudgetStop);
        }
    });
    assert_eq!(out.await.exit_status, RunExitStatus::BudgetStopped);
}

#[tokio::test]
async fn a_pause_waits_for_a_subagent_that_the_session_waits_for() {
    let sub = Some("sub");
    let script = script(&[
        uses("sub", "Agent", None),
        uses("a", "Read", sub),
        gives("a", sub),
        uses("b", "Edit", sub),
        gives("b", sub),
        gives("sub", None),
        uses("c", "Bash", None),
        gives("c", None),
        ends(),
    ]);
    let handle = start(script);
    let steering = handle.steering.clone().expect("it takes messages");
    let mut story = Vec::new();
    let out = handle.wait_with(|e| {
        if let Some((what, id)) = tool(e) {
            if (what, id) == ("starts", "a") {
                steering.pause();
            }
            story.push(format!("{what} {id}"));
        }
    });
    assert_eq!(out.await.exit_status, RunExitStatus::Paused);
    assert_eq!(story.last().map(String::as_str), Some("ends sub"));
}

#[tokio::test]
async fn a_pause_does_not_wait_for_a_tool_of_a_subagent_that_is_gone() {
    let sub = Some("sub");
    let stopped = json!({"type": "system", "subtype": "task_notification", "tool_use_id": "sub",
        "status": "stopped", "summary": "Look"});
    // Stopped in the background, and one that the session waited for. Neither says how "a" ended.
    let background = [gives("sub", None), uses("a", "Bash", sub), stopped];
    let foreground = [
        uses("a", "Bash", sub),
        gives("sub", None),
        uses("b", "Read", None),
    ];
    for middle in [background, foreground] {
        let mut lines = vec![uses("sub", "Agent", None)];
        lines.extend(middle);
        lines.extend([
            gives("b", None),
            uses("c", "Read", None),
            gives("c", None),
            ends(),
        ]);
        let handle = start(script(&lines));
        let steering = handle.steering.clone().expect("it takes messages");
        let out = handle.wait_with(|e| {
            if tool(e) == Some(("starts", "a")) {
                steering.pause();
            }
        });
        assert_eq!(out.await.exit_status, RunExitStatus::Paused);
    }
}

#[tokio::test]
async fn what_subagents_use_is_counted_once_and_with_every_round() {
    let mut totals = Vec::new();
    let out = run(recording("real_subagents_background.jsonl"), |e| {
        if let RunnerEvent::Usage { usage: u } = e {
            totals.push(
                u.input_tokens + u.output_tokens + u.cache_read_tokens + u.cache_write_tokens,
            );
        }
    })
    .await;
    // As in the last `modelUsage`. The three `usage` together have only 12, 520, 36238 and 13517.
    let used = out.usage;
    assert_eq!((used.input_tokens, used.output_tokens), (24, 1141));
    assert_eq!(
        (used.cache_read_tokens, used.cache_write_tokens),
        (78_167, 24_522)
    );
    assert!((used.cost_usd - 0.100_86).abs() < 1e-4, "{used:?}");
    // What they use while the session waits is known at once, and never taken back.
    assert!(totals.is_sorted(), "{totals:?}");
    assert!(totals.len() > 10, "{totals:?}");

    let out = run(recording("real_subagents_foreground.jsonl"), |_| {}).await;
    assert_eq!((out.usage.input_tokens, out.usage.output_tokens), (16, 997));
}

#[tokio::test]
async fn the_model_of_a_run_is_not_that_of_a_subagent() {
    let message = |id: &str, model: &str, tokens: u32, parent: Option<&str>| {
        json!({"type": "assistant", "parent_tool_use_id": parent, "message": {"id": id, "model": model,
            "content": [{"type": "text", "text": "x"}], "usage": {"input_tokens": tokens}}})
    };
    let reads = message("s", "claude-haiku-5-5", 9_000, Some("sub"));
    let own = message("m", "claude-sonnet-5-6", 10, None);
    // Stopped before it had a result, so only the live count is there.
    let out = run(script(&[own, reads.clone(), reads]), |_| {}).await;
    assert_eq!(out.model.as_deref(), Some("claude-sonnet-5-6"));
    assert_eq!(out.usage.input_tokens, 9_010);
}

#[tokio::test(start_paused = true)]
async fn a_session_that_goes_on_without_its_subagents_starts_with_an_empty_round() {
    let mut spec = RunSpec::new(".", "What have you done?");
    spec.steerable = true;
    spec.resume = Some("s".into());
    let script = recording("real_resumed_without_subagents.jsonl");
    let handle = FakeRunner::new([script.with_delay(Duration::from_secs(1))]).start(spec);
    let handle = handle.expect("it starts");
    let steering = handle.steering.clone().expect("it takes messages");
    let mut heard = 0;
    let out = handle.wait_with(|e| {
        if is_result(e) {
            let text = "Also the README.".into();
            steering.say(Message {
                id: "m1".into(),
                text,
            });
        }
        heard += u32::from(matches!(e, RunnerEvent::Heard { .. }));
    });
    let out = out.await;
    assert_eq!(out.exit_status, RunExitStatus::Success);
    assert_eq!(heard, 1, "the empty round did not close the way in");
}

#[tokio::test]
async fn an_empty_round_is_no_answer_and_earlier_costs_are_not_counted_again() {
    let whole = recording("real_resumed_without_subagents.jsonl");
    let mut cut = whole.clone();
    // The session cost $0.10086 before. The run is not told so.
    let out = run(whole, |_| {}).await;
    assert!(
        (out.usage.cost_usd - 0.003_95).abs() < 1e-4,
        "{:?}",
        out.usage
    );
    let answer = out.result_text.unwrap_or_default();
    assert!(answer.starts_with("I launched two"), "{answer}");

    let empty = cut
        .lines
        .iter()
        .position(|l| l.contains("\"num_turns\": 0"));
    cut.lines
        .truncate(empty.expect("it has an empty round") + 1);
    assert_eq!(run(cut, |_| {}).await.exit_status, RunExitStatus::Failed);
}

#[tokio::test]
async fn a_subagent_that_goes_in_circles_stops_the_session() {
    let error = "Exit code 1\nerror: no rate for EUR";
    let mut lines = vec![uses("x", "Agent", None), uses("y", "Agent", None)];
    for (id, parent) in [("a", "x"), ("b", "y"), ("c", "x"), ("d", "y"), ("e", "y")] {
        lines.push(uses(id, "Bash", Some(parent)));
        lines.push(fails(id, Some(parent), error));
    }
    let mut events = Vec::new();
    let out = run(script(&lines), |e| events.push(e.clone())).await;
    assert_eq!(out.exit_status, RunExitStatus::LoopDetected);
    let told = RunnerEvent::Circles {
        error: "error: no rate for EUR".into(),
        count: 3,
        first_call: "b".into(),
    };
    assert!(events.contains(&told), "{events:?}");
}
