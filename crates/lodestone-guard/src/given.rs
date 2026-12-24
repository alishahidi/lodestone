//! Rules of the user's library that a session is told when it uses a file they are for.

use std::io::Write;
use std::path::Path;

use crate::files::{real, with_slashes};
use crate::Rules;

/// More words of one command than this are not looked at.
const MOST_WORDS: usize = 200;

/// The rules for the files of one call that its agent was not told yet, as one text.
pub(crate) fn rules_for(files: &[&str], cwd: &Path, agent: &str, rules: &Rules) -> Option<String> {
    if rules.path_rules.is_empty() {
        return None;
    }
    let folder = real(&rules.folder);
    let name = rules.own.file_name().unwrap_or_default().to_string_lossy();
    let paths: Vec<String> = files
        .iter()
        .filter_map(|file| {
            let full = real(&cwd.join(file));
            full.strip_prefix(&folder).ok().map(with_slashes)
        })
        .collect();
    let told = rules.told.as_deref();
    let before = told.and_then(|t| std::fs::read_to_string(t).ok());
    let before = before.unwrap_or_default();
    let line = |rule: &str| format!("{agent} {rule}");
    let new = rules.path_rules.iter().filter(|rule| {
        paths.iter().any(|path| rule.covers(&name, path))
            && !before.lines().any(|l| l == line(&rule.name))
    });
    let mut lines = String::new();
    let mut text = String::new();
    for rule in new {
        lines += &format!("{}\n", line(&rule.name));
        text += &format!(
            "\n\n# `{}`, for files like {}\n\n{}",
            rule.name,
            rule.paths.join(", "),
            rule.text.trim()
        );
    }
    if text.is_empty() {
        return None;
    }
    // When it cannot be written down, it is told once more. That does no harm.
    if let Some(told) = told {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(told);
        let _ = file.and_then(|mut f| f.write_all(lines.as_bytes()));
    }
    Some(format!(
        "The user's own rules for the file that you just used. Follow them from now on, also for what you wrote already.{text}"
    ))
}

/// The files that a command names: words that are a file. A variable that the command sets itself is filled in.
pub(crate) fn files_in(command: &str, cwd: &Path) -> Vec<String> {
    let ends = |c: char| c.is_whitespace() || "'\"`;|&<>()".contains(c);
    let words = command.split(ends).filter(|w| !w.is_empty());
    let mut known: Vec<(String, String)> = Vec::new();
    let mut files = Vec::new();
    // In `SRC="src/main"` the value is the next word.
    let mut waits: Option<String> = None;
    for word in words.take(MOST_WORDS) {
        let mut word = word.to_owned();
        for (name, value) in &known {
            word = word.replace(&format!("${{{name}}}"), value);
            word = word.replace(&format!("${name}"), value);
        }
        let set = match (waits.take(), word.split_once('=')) {
            (Some(name), _) => Some((name, word.clone())),
            (None, Some((name, value))) if is_name(name) => {
                Some((name.to_owned(), value.to_owned()))
            }
            _ => None,
        };
        let parts = word.split('=').filter(|w| cwd.join(w).is_file());
        files.extend(parts.map(str::to_owned));
        match set {
            Some((name, value)) if value.is_empty() => waits = Some(name),
            Some((name, value)) => {
                known.retain(|(n, _)| *n != name);
                known.push((name, value));
                // The longest name first: `$UP` is not `$U` with a P.
                known.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
            }
            None => {}
        }
    }
    files
}

fn is_name(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use lodestone_domain::library::PathRule;
    use serde_json::{json, Value};

    use super::*;
    use crate::answer;

    #[test]
    fn a_rule_comes_with_the_first_file_it_is_for_and_again_after_the_session_forgot() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("T");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/A.java"), "class A {}").unwrap();
        std::fs::write(folder.join("notes.md"), "").unwrap();
        let rule = |name: &str, path: &str| PathRule {
            name: name.into(),
            paths: vec![path.into()],
            text: format!("Text of {name}."),
        };
        let rules = Rules {
            folder: folder.clone(),
            own: "/work/api".into(),
            path_rules: vec![
                // Written for the folder above the project.
                rule("java.md", "api/**/*.java"),
                rule("web.md", "web/**/*.java"),
                rule("notes.md", "*.md"),
            ],
            told: Some(dir.path().join("told.txt")),
            ..Rules::default()
        };
        let say = |event: &str, tool: &str, input: Value, agent: Option<&str>| {
            let input = json!({
                "hook_event_name": event, "cwd": folder, "tool_name": tool, "tool_input": input, "agent_id": agent,
            });
            let said = answer(&input.to_string(), &rules).unwrap();
            said.map(|v| {
                let text = v["hookSpecificOutput"]["additionalContext"].as_str();
                text.unwrap().to_owned()
            })
        };
        let java = json!({ "file_path": folder.join("src/A.java") });
        let read = |agent| say("PostToolUse", "Read", java.clone(), agent);
        let first = read(None).unwrap();
        assert!(first.contains("Text of java.md."), "{first}");
        assert!(!first.contains("web.md") && !first.contains("notes.md"));
        assert_eq!(read(None), None);
        // Another agent has a memory of its own.
        assert!(read(Some("helper")).is_some());
        // A command that shows a file counts too, and one that names none does not.
        let shown = say(
            "PostToolUse",
            "Bash",
            json!({ "command": "cat 'notes.md' | head" }),
            None,
        );
        assert!(shown.unwrap().contains("Text of notes.md."));
        for command in [
            "D=src; cat $D/A.java",
            "D=\"src\" && head ${D}/A.java",
            "DD=no D=src DD=x; cat $D/A.java",
        ] {
            let agent = Some(command);
            let said = say("PostToolUse", "Bash", json!({ "command": command }), agent);
            assert!(said.is_some_and(|t| t.contains("java.md")), "{command}");
        }
        let none = say("PostToolUse", "Bash", json!({ "command": "ls src" }), None);
        assert_eq!(none, None);
        say("SessionStart", "", json!({}), None);
        assert!(read(None).is_some());
    }
}
