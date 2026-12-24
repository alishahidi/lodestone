//! The answers to Claude Code's hooks (checked with 2.1.355).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::bash::{judge, Verdict};
use crate::files::{changed_outside, refuse_change};
use crate::given::{files_in, rules_for};
use crate::private::{judge_read, judge_search};
use crate::{Rules, Unsure};

/// What Claude Code says about what it is going to do.
#[derive(Debug, Deserialize)]
struct Input {
    hook_event_name: String,
    cwd: PathBuf,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: Value,
    /// It goes on only because it was sent back before.
    #[serde(default)]
    stop_hook_active: bool,
    /// The agent that the session started for a part of its work.
    #[serde(default)]
    agent_id: Option<String>,
}

/// Answers one question of Claude Code. `None` means that nothing speaks against it. An error means
/// that there is no answer, and then it must not go ahead.
pub fn answer(input: &str, rules: &Rules) -> Result<Option<Value>, String> {
    let input: Input = serde_json::from_str(input)
        .map_err(|e| format!("Lodestone does not understand this call: {e}"))?;
    match input.hook_event_name.as_str() {
        "PreToolUse" => Ok(decision(before_tool(&input, rules)?, rules.unsure)),
        "PostToolUse" => Ok(after_tool(&input, rules)),
        "SessionStart" => {
            if let Some(told) = &rules.told {
                let _ = std::fs::remove_file(told);
            }
            Ok(None)
        }
        "Stop" | "SubagentStop" if !input.stop_hook_active => before_end(rules),
        _ => Ok(None),
    }
}

fn before_tool(input: &Input, rules: &Rules) -> Result<Verdict, String> {
    let text = |key: &str| input.tool_input.get(key).and_then(Value::as_str);
    if matches!(input.tool_name.as_str(), "Bash" | "Monitor") {
        let command = text("command").ok_or("The command is missing.")?;
        return Ok(judge(command, Some(&input.cwd), rules));
    }
    if matches!(input.tool_name.as_str(), "Read" | "Grep" | "Glob") {
        let folder = text("path").unwrap_or(".");
        let inside = match input.tool_name.as_str() {
            "Glob" => text("pattern"),
            "Grep" => text("glob"),
            _ => None,
        };
        let joined = inside.map(|i| Path::new(folder).join(i).to_string_lossy().into_owned());
        let named = [text("file_path"), text("path"), inside, joined.as_deref()];
        let judged = named.into_iter().flatten();
        let mut judged: Vec<Verdict> = judged.map(|p| judge_read(p, &input.cwd, rules)).collect();
        if input.tool_name == "Grep" {
            judged.push(judge_search(folder, &input.cwd, rules));
        }
        let refused = judged.into_iter().find(|v| *v != Verdict::Fine);
        return Ok(refused.unwrap_or(Verdict::Fine));
    }
    let path = text("file_path").or_else(|| text("notebook_path"));
    let path = path.ok_or("The path of the file is missing.")?;
    if let refused @ Verdict::Refused(_) = judge_read(path, &input.cwd, rules) {
        return Ok(refused);
    }
    let refused = refuse_change(Path::new(path), &input.cwd, rules);
    Ok(refused.map_or_else(Verdict::Refused, |()| Verdict::Fine))
}

/// Hands the session the message that was left for it, and the rules for the file that it used.
fn after_tool(input: &Input, rules: &Rules) -> Option<Value> {
    let text = |key: &str| input.tool_input.get(key).and_then(Value::as_str);
    let files = match input.tool_name.as_str() {
        "Bash" => files_in(text("command").unwrap_or_default(), &input.cwd),
        "Read" | "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => {
            let named = text("file_path").or_else(|| text("notebook_path"));
            named.into_iter().map(str::to_owned).collect()
        }
        _ => vec![],
    };
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let agent = input.agent_id.as_deref().unwrap_or("-");
    let given = rules_for(&files, &input.cwd, agent, rules);
    let said: Vec<String> = advice(rules).into_iter().chain(given).collect();
    if said.is_empty() {
        return None;
    }
    let text = said.join("\n\n");
    Some(json!({ "hookSpecificOutput": {
        "hookEventName": "PostToolUse",
        "additionalContext": text,
    }}))
}

/// The message that was left for the session. Whoever removes it first has it.
fn advice(rules: &Rules) -> Option<String> {
    let path = rules.advice.as_ref()?;
    let text = std::fs::read_to_string(path).ok()?;
    std::fs::remove_file(path).ok()?;
    Some(text)
}

fn decision(verdict: Verdict, unsure: Unsure) -> Option<Value> {
    let (decision, why) = match (verdict, unsure) {
        (Verdict::Fine, _) | (Verdict::Unsure(_), Unsure::Allow) => return None,
        (Verdict::Refused(why), _) => ("deny", why),
        (Verdict::Unsure(why), Unsure::Ask) => ("ask", why),
        (Verdict::Unsure(why), Unsure::Refuse) => (
            "deny",
            format!("{why} Nobody can be asked about it. Do without it."),
        ),
    };
    Some(json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": decision,
        "permissionDecisionReason": why,
    }}))
}

/// Before a session ends, it puts right what it changed outside its paths, for example with a
/// command. That is cheaper than another attempt. It is told once: the verifier has the last word.
fn before_end(rules: &Rules) -> Result<Option<Value>, String> {
    let outside = changed_outside(rules)?;
    if outside.is_empty() {
        return Ok(None);
    }
    let reason = format!(
        "These files changed, and they are outside the task's paths ({}):\n{}\nUndo these changes, \
         for example with `git restore`, and delete new files there. Then end with the summary of \
         the whole task.",
        rules.scope.join(", "),
        outside.join("\n")
    );
    Ok(Some(json!({ "decision": "block", "reason": reason })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(unsure: Unsure) -> Rules {
        Rules {
            folder: "/data/T".into(),
            own: "/work/billing-api".into(),
            scope: vec!["src/**".into()],
            unsure,
            ..Rules::default()
        }
    }

    fn ask(tool: &str, input: Value, unsure: Unsure) -> Option<String> {
        let input = json!({
            "hook_event_name": "PreToolUse", "cwd": "/data/T",
            "tool_name": tool, "tool_input": input,
        });
        let answer = answer(&input.to_string(), &rules(unsure)).unwrap()?;
        let decision = &answer["hookSpecificOutput"]["permissionDecision"];
        Some(decision.as_str().unwrap().to_owned())
    }

    #[test]
    fn each_tool_gets_its_answer() {
        let bash = |command: &str, unsure| ask("Bash", json!({ "command": command }), unsure);
        assert_eq!(bash("cargo test", Unsure::Ask), None);
        assert_eq!(bash("docker ps", Unsure::Ask).as_deref(), Some("ask"));
        assert_eq!(bash("docker ps", Unsure::Refuse).as_deref(), Some("deny"));
        assert_eq!(bash("docker ps", Unsure::Allow), None);
        assert_eq!(bash("git push", Unsure::Allow).as_deref(), Some("deny"));
        let edit = |tool, path: &str| ask(tool, json!({ "file_path": path }), Unsure::Allow);
        assert_eq!(edit("Edit", "/data/T/src/a.rs"), None);
        assert_eq!(edit("Write", "/data/T/a.rs").as_deref(), Some("deny"));
        for (tool, input) in [
            ("Read", json!({ "file_path": "~/.ssh/id_rsa" })),
            ("Grep", json!({ "pattern": "key", "path": "~/.aws" })),
            ("Glob", json!({ "pattern": "~/.ssh/*" })),
            ("Glob", json!({ "path": "~", "pattern": ".ssh/*" })),
            (
                "Grep",
                json!({ "pattern": "x", "path": "~", "glob": ".ssh/*" }),
            ),
            ("Grep", json!({ "pattern": "x", "path": "~" })),
            ("Monitor", json!({ "command": "git push" })),
        ] {
            assert_eq!(ask(tool, input, Unsure::Allow).as_deref(), Some("deny"));
        }
        let fine = json!({ "pattern": "**/*.rs" });
        assert_eq!(ask("Glob", fine, Unsure::Ask), None);
        assert_eq!(edit("Read", "/data/T/a.rs"), None);
        let notebook = json!({ "notebook_path": "/data/T/a.ipynb" });
        let answer = ask("NotebookEdit", notebook, Unsure::Allow);
        assert_eq!(answer.as_deref(), Some("deny"));
    }

    #[test]
    fn a_message_is_heard_once() {
        let dir = tempfile::tempdir().unwrap();
        let rules = Rules {
            advice: Some(dir.path().join("a.advice.txt")),
            ..rules(Unsure::Ask)
        };
        let input = r#"{"hook_event_name": "PostToolUse", "cwd": "/data/T", "tool_name": "Read"}"#;
        assert_eq!(answer(input, &rules), Ok(None));
        crate::advise(rules.advice.as_ref().unwrap(), "Go back.").unwrap();
        let said = answer(input, &rules).unwrap().unwrap();
        assert_eq!(said["hookSpecificOutput"]["additionalContext"], "Go back.");
        assert_eq!(answer(input, &rules), Ok(None));
    }

    #[test]
    fn what_is_not_understood_does_not_go_ahead() {
        let rules = rules(Unsure::Allow);
        for input in [
            "",
            "{}",
            r#"{"hook_event_name": "PreToolUse", "cwd": "/", "tool_name": "Bash"}"#,
            r#"{"hook_event_name": "PreToolUse", "cwd": "/", "tool_name": "Write", "tool_input": {}}"#,
            // Its folder is not there, so nobody knows what changed.
            r#"{"hook_event_name": "Stop", "cwd": "/"}"#,
        ] {
            assert!(answer(input, &rules).is_err(), "{input}");
        }
        let again = r#"{"hook_event_name": "Stop", "cwd": "/", "stop_hook_active": true}"#;
        assert_eq!(answer(again, &rules), Ok(None));
    }
}
