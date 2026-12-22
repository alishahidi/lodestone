//! The program as Claude Code starts it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use lodestone_guard::{Rules, Unsure};
use serde_json::{json, Value};

fn ask(args: &[&Path], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lodestone-hook"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the test can be set up");
    // It may end before it has read everything.
    let _ = child
        .stdin
        .take()
        .expect("the test can be set up")
        .write_all(input.as_bytes());
    child.wait_with_output().expect("the test can be set up")
}

fn git(folder: &Path, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(folder).status();
    assert!(done.expect("the test can be set up").success());
}

fn set_up(folder: &Path) -> std::path::PathBuf {
    let rules = Rules {
        folder: folder.canonicalize().expect("the test can be set up"),
        own: "/work/billing-api".into(),
        scope: vec!["src/**".into()],
        unsure: Unsure::Ask,
        ..Rules::default()
    };
    let file = folder.join("../rules.json");
    rules.save(&file).expect("the test can be set up");
    file
}

#[test]
fn it_answers_as_claude_code_expects() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("T");
    std::fs::create_dir_all(folder.join("src")).unwrap();
    let rules = set_up(&folder);
    let bash = |command: &str| {
        let input = json!({
            "hook_event_name": "PreToolUse", "cwd": folder,
            "tool_name": "Bash", "tool_input": { "command": command },
        });
        ask(&[&rules], &input.to_string())
    };
    let fine = bash("cargo test");
    assert!(fine.status.success() && fine.stdout.is_empty());
    let refused = bash("cd src; git push");
    assert!(refused.status.success());
    let answer: Value = serde_json::from_slice(&refused.stdout).unwrap();
    let said = &answer["hookSpecificOutput"];
    assert_eq!(said["permissionDecision"], "deny");
    assert!(said["permissionDecisionReason"]
        .as_str()
        .unwrap()
        .contains("git push"));

    // Slow only once, when the system reads the program from the disk.
    let quickest = (0..5).map(|_| {
        let start = Instant::now();
        bash("cargo test");
        start.elapsed()
    });
    assert!(quickest.min().unwrap() < Duration::from_millis(50));
}

#[test]
fn without_an_answer_nothing_goes_ahead() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("rules.json");
    std::fs::write(&broken, "{").unwrap();
    let missing = dir.path().join("none.json");
    for args in [&[][..], &[broken.as_path()], &[missing.as_path()]] {
        let output = ask(args, "{}");
        // Every other code would let the call go ahead.
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("does not go ahead"));
    }
}

#[test]
fn a_session_undoes_what_it_changed_outside_before_it_ends() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("T");
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("main.rs"), "a").unwrap();
    git(&folder, &["init", "--quiet"]);
    git(&folder, &["add", "."]);
    let name = ["-c", "user.name=Acme", "-c", "user.email=dev@acme.example"];
    git(
        &folder,
        &[&name[..], &["commit", "--quiet", "-m", "First"]].concat(),
    );
    let rules = set_up(&folder);
    let end = |again: bool| {
        let input = json!({ "hook_event_name": "Stop", "cwd": folder, "stop_hook_active": again });
        let output = ask(&[&rules], &input.to_string());
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    std::fs::write(folder.join("src/new file.rs"), "b").unwrap();
    assert_eq!(end(false), "");
    std::fs::write(folder.join("main.rs"), "b").unwrap();
    std::fs::write(folder.join("note.md"), "b").unwrap();
    let answer: Value = serde_json::from_str(&end(false)).unwrap();
    assert_eq!(answer["decision"], "block");
    let reason = answer["reason"].as_str().unwrap();
    assert!(reason.contains("main.rs\nnote.md\n") && !reason.contains("new file.rs"));
    // Told once. The verifier decides.
    assert_eq!(end(true), "");
}
