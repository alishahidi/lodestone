//! Messages to a session while it works, a pause between two steps, and going on with it.

mod common;

use std::time::Duration;

use lodestone_domain::RunExitStatus;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::{
    read_log, AgentRunner, CancelReason, LogKind, Message, RunHandle, RunOutcome, RunSpec,
    RunnerEvent,
};
use serde_json::{json, Value};

fn uses(id: &str) -> Value {
    let call = json!({"type": "tool_use", "id": id, "name": "Bash", "input": {"command": "ls"}});
    let usage = json!({"input_tokens": 1, "output_tokens": 1});
    json!({"type": "assistant", "message": {"id": id, "content": [call], "usage": usage}})
}

fn gives(id: &str) -> Value {
    let result = json!({"type": "tool_result", "tool_use_id": id, "content": "x"});
    json!({"type": "user", "message": {"content": [result]}})
}

fn ends(cost: f64) -> Value {
    json!({"type": "result", "subtype": "success", "is_error": false, "result": "Done.",
        "usage": {"input_tokens": 10, "output_tokens": 5}, "total_cost_usd": cost})
}

/// Two steps and an end, slow enough to talk to it.
fn two_steps() -> FakeScript {
    let init = json!({"type": "system", "subtype": "init", "session_id": "s"});
    let lines = [
        init,
        uses("a"),
        gives("a"),
        uses("b"),
        gives("b"),
        ends(0.02),
    ];
    let text: Vec<_> = lines.iter().map(Value::to_string).collect();
    FakeScript::from_text(&text.join("\n")).with_delay(Duration::from_millis(30))
}

fn steerable() -> RunSpec {
    let mut spec = RunSpec::new(".", "Add a rate");
    spec.steerable = true;
    spec
}

fn message(id: &str, text: &str) -> Message {
    Message {
        id: id.into(),
        text: text.into(),
    }
}

/// What came out of a run: the steps and the messages in their order.
async fn story(
    handle: RunHandle,
    mut on_event: impl FnMut(&RunnerEvent),
) -> (Vec<String>, RunOutcome) {
    let mut story = Vec::new();
    let outcome = handle.wait_with(|event| {
        on_event(event);
        match event {
            RunnerEvent::Heard { message_id } => story.push(format!("heard {message_id}")),
            RunnerEvent::Stream { event } => {
                let event = serde_json::to_value(event).expect("it can be written");
                let id = event["id"].as_str().or(event["tool_use_id"].as_str());
                if let Some(id) = id {
                    story.push(format!(
                        "{} {id}",
                        event["type"].as_str().unwrap_or_default()
                    ));
                }
            }
            _ => {}
        }
    });
    let outcome = tokio::time::timeout(Duration::from_secs(10), outcome).await;
    (story, outcome.expect("the run ends"))
}

/// True when the session starts to use this tool.
fn starts(event: &RunnerEvent, id: &str) -> bool {
    let text = serde_json::to_string(event).expect("it can be written");
    text.contains("tool_use\"") && text.contains(&format!("\"id\":\"{id}\""))
}

#[tokio::test]
async fn a_message_is_heard_after_the_step_that_runs() {
    let handle = FakeRunner::new([two_steps()]).start(steerable()).unwrap();
    let steering = handle.steering.clone().unwrap();
    let (story, outcome) = story(handle, |event| {
        if starts(event, "a") {
            assert!(steering.say(message("m1", "Also the README.")));
            // The same one again is not said twice.
            assert!(steering.say(message("m1", "Also the README.")));
        }
    })
    .await;
    let expected = [
        "tool_use a",
        "tool_result a",
        "heard m1",
        "tool_use b",
        "tool_result b",
    ];
    assert_eq!(story, expected);
    assert_eq!(outcome.exit_status, RunExitStatus::Success);
    assert!(!steering.say(message("m2", "Too late.")));
}

#[tokio::test]
async fn a_message_in_the_last_moment_gets_a_round_of_its_own() {
    let mut script = two_steps();
    // Said after the last step, so the session has nothing left to do before its end.
    script.lines.truncate(4);
    script.lines.push(ends(0.02).to_string());
    let handle = FakeRunner::new([script]).start(steerable()).unwrap();
    let steering = handle.steering.clone().unwrap();
    let (story, outcome) = story(handle, |event| {
        if starts(event, "b") {
            steering.say(message("m1", "Also the README."));
        }
    })
    .await;
    assert_eq!(story.last().unwrap(), "heard m1");
    assert_eq!(outcome.exit_status, RunExitStatus::Success);
    // The tokens of both rounds. The cost is that of the session, so it is not added.
    assert_eq!(outcome.usage.input_tokens, 20);
    assert!(
        (outcome.usage.cost_usd - 0.03).abs() < 1e-9,
        "{:?}",
        outcome.usage
    );
}

#[tokio::test]
async fn a_pause_waits_for_the_step_that_runs() {
    let handle = FakeRunner::new([two_steps()]).start(steerable()).unwrap();
    let steering = handle.steering.clone().unwrap();
    let (story, outcome) = story(handle, |event| {
        if starts(event, "a") {
            steering.say(message("m1", "Also the README."));
            steering.pause();
            steering.say(message("m2", "And the notes."));
        }
    })
    .await;
    assert!(
        story.starts_with(&["tool_use a".into(), "tool_result a".into()]),
        "{story:?}"
    );
    assert!(
        !story.iter().any(|s| s.ends_with(" b") || s == "heard m2"),
        "{story:?}"
    );
    assert_eq!(outcome.exit_status, RunExitStatus::Paused);
    assert_eq!(outcome.session_id.as_deref(), Some("s"));
    assert!(
        outcome.usage.cost_usd > 0.0,
        "the tokens and the cost are known"
    );
}

#[tokio::test]
async fn a_pause_that_comes_too_late_changes_nothing() {
    let mut script = two_steps();
    script.lines.truncate(4);
    script.lines.push(ends(0.02).to_string());
    let handle = FakeRunner::new([script]).start(steerable()).unwrap();
    let steering = handle.steering.clone().unwrap();
    let (_, outcome) = story(handle, |event| {
        if starts(event, "b") {
            steering.pause();
        }
    })
    .await;
    assert_eq!(outcome.exit_status, RunExitStatus::Success);
}

#[tokio::test]
async fn a_cancel_counts_more_than_a_pause() {
    let handle = FakeRunner::new([two_steps()]).start(steerable()).unwrap();
    let (steering, canceller) = (handle.steering.clone().unwrap(), handle.canceller.clone());
    let (_, outcome) = story(handle, |event| {
        if starts(event, "a") {
            steering.pause();
            canceller.cancel(CancelReason::User);
        }
    })
    .await;
    assert_eq!(outcome.exit_status, RunExitStatus::Cancelled);
}

#[tokio::test]
async fn a_session_that_goes_on_costs_only_what_is_new() {
    let mut spec = steerable();
    spec.resume = Some("s".into());
    spec.cost_before = 0.015;
    let handle = FakeRunner::new([two_steps()]).start(spec).unwrap();
    let outcome = handle.wait().await;
    assert!((outcome.usage.cost_usd - 0.005).abs() < 1e-9);
}

#[tokio::test]
async fn the_log_shows_what_the_user_said_and_not_the_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.jsonl");
    let mut spec = steerable();
    spec.log_path = Some(path.clone());
    let handle = FakeRunner::new([two_steps()]).start(spec).unwrap();
    let steering = handle.steering.clone().unwrap();
    story(handle, |event| {
        if starts(event, "a") {
            steering.say(message("m1", "Also the README."));
        }
    })
    .await;
    let page = read_log(&path, None).await.unwrap();
    let mut you = page.lines.iter().filter(|l| l.kind == LogKind::You);
    assert_eq!(you.next().unwrap().text, "Also the README.");
    assert!(you.next().is_none());
}

#[tokio::test]
async fn the_log_of_a_paused_session_does_not_end_with_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.jsonl");
    let mut spec = steerable();
    spec.log_path = Some(path.clone());
    let handle = FakeRunner::new([two_steps()]).start(spec).unwrap();
    let steering = handle.steering.clone().unwrap();
    let (_, outcome) = story(handle, |event| {
        if starts(event, "a") {
            steering.pause();
        }
    })
    .await;
    assert_eq!(outcome.exit_status, RunExitStatus::Paused);
    let page = read_log(&path, None).await.unwrap();
    let kinds: Vec<_> = page.lines.iter().map(|l| l.kind).collect();
    assert_eq!(kinds, [LogKind::Tool, LogKind::Output]);
}

/// A program that reads its messages as Claude Code does, one line each.
#[cfg(unix)]
#[tokio::test]
async fn a_real_program_gets_each_message_as_a_line_and_the_end_of_them() {
    use lodestone_runner::ClaudeRunner;

    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("claude");
    let script = "#!/bin/bash\necho \"$@\" > args.txt\n\
        echo \"$CLAUDE_CODE_DISABLE_BACKGROUND_TASKS\" > background.txt\n\
        read -r prompt; echo \"$prompt\" > lines.txt\n\
        echo '{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s\"}'\n\
        echo '{\"type\":\"assistant\",\"message\":{\"id\":\"a\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}'\n\
        read -r next; echo \"$next\" >> lines.txt\n\
        echo \"${next/\\{/\\{\\\"isReplay\\\":true,}\"\n\
        echo '{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"ok\"}'\n\
        while read -r more; do echo \"$more\" >> lines.txt; done\n";
    common::write_program(&program, script);
    let mut spec = steerable();
    spec.cwd = dir.path().into();
    spec.prompt = "Add a rate\nand \"quotes\"".into();
    let handle = ClaudeRunner::new(&program).start(spec).unwrap();
    let steering = handle.steering.clone().unwrap();
    let (story, outcome) = story(handle, |event| {
        if serde_json::to_string(event).unwrap().contains("\"hi\"") {
            steering.say(message("m1", "Also the README.\nThanks"));
        }
    })
    .await;
    assert_eq!(
        outcome.exit_status,
        RunExitStatus::Success,
        "{:?}",
        outcome.error
    );
    assert_eq!(story, ["heard m1"]);
    let lines = std::fs::read_to_string(dir.path().join("lines.txt")).unwrap();
    let said: Vec<Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let texts: Vec<_> = said.iter().map(|l| &l["message"]["content"]).collect();
    assert_eq!(
        texts,
        ["Add a rate\nand \"quotes\"", "Also the README.\nThanks"]
    );
    assert_ne!(said[0]["uuid"], said[1]["uuid"]);
    let background = std::fs::read_to_string(dir.path().join("background.txt")).unwrap();
    assert_eq!(background, "1\n", "nothing works on in the background");
    let args = std::fs::read_to_string(dir.path().join("args.txt")).unwrap();
    assert!(
        args.contains("--input-format stream-json --replay-user-messages"),
        "{args}"
    );
}

/// One edit that does not match, then a look at the file and the same edit done right.
fn missed_and_done(n: usize) -> Vec<Value> {
    let call = |id: String, name: &str| {
        let input = json!({"file_path": "src/rate.ts", "old_string": format!("part {n}")});
        let call = json!({"type": "tool_use", "id": id, "name": name, "input": input});
        json!({"type": "assistant", "message": {"id": id, "content": [call]}})
    };
    let result = |id: String, is_error: bool, text: String| {
        let result = json!({"type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": text});
        json!({"type": "user", "message": {"content": [result]}})
    };
    let missed = format!(
        "<tool_use_error>String to replace not found in file.\nString: part {n}</tool_use_error>"
    );
    vec![
        call(format!("miss-{n}"), "Edit"),
        result(format!("miss-{n}"), true, missed),
        call(format!("read-{n}"), "Read"),
        result(format!("read-{n}"), false, "text".into()),
        call(format!("done-{n}"), "Edit"),
        result(
            format!("done-{n}"),
            false,
            "The file has been updated.".into(),
        ),
    ]
}

#[tokio::test]
async fn an_error_that_was_put_right_each_time_is_no_circle() {
    let mut lines = vec![json!({"type": "system", "subtype": "init", "session_id": "s"})];
    // A long session: three different edits missed once each, and each was done at the second try.
    lines.extend((0..3).flat_map(missed_and_done));
    lines.push(ends(0.02));
    let text: Vec<_> = lines.iter().map(Value::to_string).collect();
    let runner = FakeRunner::new([FakeScript::from_text(&text.join("\n"))]);
    let outcome = runner.start(steerable()).unwrap().wait().await;
    assert_eq!(
        outcome.exit_status,
        RunExitStatus::Success,
        "{:?}",
        outcome.error
    );
}

#[tokio::test]
async fn a_test_that_passed_in_between_is_no_circle() {
    let mut lines = vec![json!({"type": "system", "subtype": "init", "session_id": "s"})];
    for n in 0..3 {
        for (step, is_error) in [("red", true), ("green", false)] {
            let id = format!("{step}-{n}");
            let input = json!({"command": "npx jest"});
            let call = json!({"type": "tool_use", "id": id, "name": "Bash", "input": input});
            lines.push(json!({"type": "assistant", "message": {"id": id, "content": [call]}}));
            let text = if is_error {
                format!("Exit code 1\nFAIL src/rate.test.ts\n  ● rate › case {}\n    expect(received).toBe(expected)\nTests: 1 failed, {n} passed", ["eur", "usd", "gbp"][n])
            } else {
                format!("PASS src/rate.test.ts\nTests: {} passed", n + 1)
            };
            let result = json!({"type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": text});
            lines.push(json!({"type": "user", "message": {"content": [result]}}));
        }
    }
    lines.push(ends(0.02));
    let text: Vec<_> = lines.iter().map(Value::to_string).collect();
    let runner = FakeRunner::new([FakeScript::from_text(&text.join("\n"))]);
    let outcome = runner.start(steerable()).unwrap().wait().await;
    assert_eq!(
        outcome.exit_status,
        RunExitStatus::Success,
        "{:?}",
        outcome.error
    );
}
