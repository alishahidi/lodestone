//! The log of a run, for people: what Claude Code said, which tools it used, and what came of them.

use std::io::SeekFrom;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, BufReader};

use crate::stream::{content_text, parse_line, StreamEvent};

/// Bytes after which a page ends. Without a place to start, a log is read from this far before its
/// end: a long one is not worth the wait.
const PAGE: u64 = 512 * 1024;
/// Most characters of what a tool was given or gave back. The window shows the start until somebody wants all of it.
const MAX_TEXT: usize = 20_000;
/// Most characters of what Claude Code said at once.
const MAX_SAID: usize = 20_000;

/// What a line of the log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    /// Claude Code said something.
    Said,
    /// The user said something to it.
    You,
    /// It used a tool.
    Tool,
    /// What the tool gave back.
    Output,
    /// The tool, a request or the run failed.
    Error,
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LogLine {
    /// When, as Claude Code wrote it (ISO 8601). `None` when it did not say.
    pub at: Option<String>,
    /// What it is.
    pub kind: LogKind,
    /// The tool, for [`LogKind::Tool`].
    pub tool: Option<String>,
    /// Connects the use of a tool with what it gave back.
    pub call: Option<String>,
    /// The `call` of the subagent that did it. `None` for the session itself.
    pub parent: Option<String>,
    /// The text.
    pub text: String,
}

/// A part of a log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LogPage {
    /// Its lines, oldest first.
    pub lines: Vec<LogLine>,
    /// Where the next page starts.
    pub next: u64,
    /// The beginning of the log was left out.
    pub cut: bool,
    /// There is more already.
    pub more: bool,
}

/// Reads the lines a run has written since `from`. A line that is not whole yet is left for the next
/// time. A log that does not exist yet is empty.
pub async fn read_log(path: &Path, from: Option<u64>) -> std::io::Result<LogPage> {
    let mut file = match tokio::fs::File::open(path).await {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LogPage::default()),
        Err(e) => return Err(e),
    };
    let len = file.metadata().await?.len();
    let start = from.unwrap_or(len.saturating_sub(PAGE)).min(len);
    let mut page = LogPage {
        next: start,
        cut: from.is_none() && start > 0,
        ..LogPage::default()
    };
    if page.cut {
        // From the byte before, so that a line that starts exactly here is not lost.
        file.seek(SeekFrom::Start(start - 1)).await?;
    } else {
        file.seek(SeekFrom::Start(start)).await?;
    }
    // What is written from now on is for the next time.
    let mut reader = BufReader::new(file).take(len - start + u64::from(page.cut));
    let mut raw = Vec::new();
    if page.cut {
        let skipped = reader.read_until(b'\n', &mut raw).await?;
        page.next = start - 1 + skipped as u64;
    }
    while page.next - start < PAGE {
        raw.clear();
        let read = reader.read_until(b'\n', &mut raw).await?;
        if raw.last() != Some(&b'\n') {
            return Ok(page);
        }
        page.next += read as u64;
        page.lines.extend(lines_of(&String::from_utf8_lossy(&raw)));
    }
    page.more = page.next < len;
    Ok(page)
}

/// What one raw line says to people. Nothing when it says nothing to them.
fn lines_of(raw: &str) -> Vec<LogLine> {
    let Ok(events) = parse_line(raw) else {
        return Vec::new();
    };
    let raw = serde_json::from_str::<Value>(raw).unwrap_or_default();
    let at = raw.get("timestamp").or_else(|| raw.get("written_at"));
    let at = at.and_then(Value::as_str).map(str::to_owned);
    let answer = answer_of_subagent(&raw);
    let lines = events.into_iter().filter_map(line_of);
    lines
        .map(|line| {
            let text = answer.clone().filter(|_| line.kind == LogKind::Output);
            LogLine {
                at: at.clone(),
                text: text.unwrap_or(line.text),
                ..line
            }
        })
        .collect()
}

/// What a subagent gave back, for people. Claude Code wraps it in notes that are for the model alone.
fn answer_of_subagent(raw: &Value) -> Option<String> {
    let result = raw.get("tool_use_result")?;
    result.get("agentId")?;
    if result.get("isAsync").and_then(Value::as_bool) == Some(true) {
        return Some("Works in the background.".into());
    }
    let answer = content_text(result.get("content"));
    (!answer.trim().is_empty()).then(|| short(&answer, MAX_TEXT))
}

fn line_of(event: StreamEvent) -> Option<LogLine> {
    let line = |kind, text| LogLine {
        at: None,
        kind,
        tool: None,
        call: None,
        parent: None,
        text,
    };
    let line = match event {
        StreamEvent::Text {
            text,
            parent_tool_use_id,
            ..
        } => LogLine {
            parent: parent_tool_use_id,
            ..line(LogKind::Said, short(&text, MAX_SAID))
        },
        StreamEvent::Heard { text, .. } => line(LogKind::You, short(&text, MAX_SAID)),
        StreamEvent::ToolUse {
            id,
            name,
            input,
            parent_tool_use_id,
            ..
        } => LogLine {
            call: Some(id),
            parent: parent_tool_use_id,
            text: given(&name, &input),
            tool: Some(name),
            ..line(LogKind::Tool, String::new())
        },
        StreamEvent::ToolResult {
            tool_use_id,
            is_error,
            content,
            parent_tool_use_id,
            ..
        } => LogLine {
            call: Some(tool_use_id),
            parent: parent_tool_use_id,
            ..line(
                if is_error {
                    LogKind::Error
                } else {
                    LogKind::Output
                },
                short(&content, MAX_TEXT),
            )
        },
        StreamEvent::SubagentEnded {
            call,
            error: Some(error),
        } => LogLine {
            parent: Some(call),
            ..line(LogKind::Error, short(&error, MAX_TEXT))
        },
        StreamEvent::Retry {
            attempt,
            max,
            status,
        } => {
            let why = match status {
                Some(status) => format!("Anthropic answered {status}"),
                None => "No connection".to_owned(),
            };
            line(LogKind::Error, format!("{why}. Try {attempt} of {max}."))
        }
        StreamEvent::Result(result) if result.is_error => {
            let why = result.errors.first().cloned().or(result.result);
            line(
                LogKind::Error,
                short(&why.unwrap_or(result.subtype), MAX_TEXT),
            )
        }
        _ => return None,
    };
    let empty = line.text.is_empty() && line.kind != LogKind::Tool;
    (!empty).then_some(line)
}

/// What a tool works on: the file's name, or the first text that says it. For a subagent, what it is
/// there for.
fn given(tool: &str, input: &Value) -> String {
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    if matches!(tool, "Agent" | "Task") {
        let what = text("description").or_else(|| text("prompt"));
        let what = short(what.unwrap_or_default(), MAX_TEXT);
        return match text("subagent_type").filter(|kind| !kind.is_empty()) {
            Some(kind) if what.is_empty() => kind.to_owned(),
            Some(kind) => format!("{kind}: {what}"),
            None => what,
        };
    }
    if let Some(path) = text("file_path").or_else(|| text("notebook_path")) {
        return path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
    }
    let keys = [
        "command",
        "pattern",
        "description",
        "query",
        "url",
        "path",
        "skill",
        // Lodestone's own tools.
        "title",
        "what",
        "text",
    ];
    let said = keys.into_iter().find_map(text);
    short(said.unwrap_or_default(), MAX_TEXT)
}

/// The start of a long text.
fn short(text: &str, most: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(text: &str) -> String {
        let block = json!({"type": "text", "text": text});
        let message = json!({"id": "m", "content": [block], "usage": {}});
        format!("{}\n", json!({"type": "assistant", "message": message}))
    }

    fn texts(page: &LogPage) -> Vec<&str> {
        page.lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[tokio::test]
    async fn a_recorded_run_reads_like_a_story() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/real_tool_use.jsonl"
        );
        let page = read_log(Path::new(file), None).await.unwrap();
        let short: Vec<_> = page
            .lines
            .iter()
            .map(|l| (l.kind, l.tool.as_deref().unwrap_or(""), l.text.as_str()))
            .collect();
        assert_eq!(short[0], (LogKind::Tool, "Read", "a.txt"));
        assert_eq!(short[1].0, LogKind::Output);
        assert_eq!(short[2], (LogKind::Tool, "Read", "missing.txt"));
        assert_eq!(short[3].0, LogKind::Error);
        assert!(short[3].2.starts_with("File does not exist."), "{short:?}");
        assert_eq!(short[4], (LogKind::Said, "", "pineapple"));
        assert_eq!(short.len(), 5);
        assert_eq!(page.lines[0].call, page.lines[1].call);
        assert_eq!(
            page.lines[0].at.as_deref(),
            Some("2026-12-21T11:35:40.394Z")
        );
        assert!(!page.cut && !page.more);
    }

    #[tokio::test]
    async fn a_page_goes_on_where_the_last_one_ended() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run.jsonl");
        assert_eq!(read_log(&path, None).await.unwrap(), LogPage::default());
        let (one, two) = (said("one"), said("two"));
        let half = two.len() / 2;
        std::fs::write(&path, format!("{one}not json\n{}", &two[..half])).unwrap();
        let first = read_log(&path, None).await.unwrap();
        assert_eq!(texts(&first), ["one"]);
        std::fs::write(&path, format!("{one}not json\n{two}")).unwrap();
        let second = read_log(&path, Some(first.next)).await.unwrap();
        assert_eq!(texts(&second), ["two"]);
        let nothing = read_log(&path, Some(second.next)).await.unwrap();
        assert_eq!((nothing.lines.len(), nothing.next), (0, second.next));
        // A log that became shorter is no reason to fail.
        assert!(read_log(&path, Some(1_000_000)).await.is_ok());
    }

    #[tokio::test]
    async fn a_long_log_is_read_from_near_its_end_in_whole_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run.jsonl");
        let count = 9_000;
        let all: String = (0..count).map(|n| said(&format!("line {n}"))).collect();
        assert!(all.len() as u64 > PAGE);
        std::fs::write(&path, &all).unwrap();
        let end = read_log(&path, None).await.unwrap();
        assert!(end.cut && !end.more);
        assert_eq!(texts(&end).last(), Some(&"line 8999"));
        assert!(texts(&end).iter().all(|t| t.starts_with("line ")));
        // From the start, page by page, nothing is lost.
        let (mut from, mut seen) = (0, 0);
        loop {
            let page = read_log(&path, Some(from)).await.unwrap();
            seen += page.lines.len();
            from = page.next;
            if !page.more {
                break;
            }
        }
        assert_eq!(seen, count);
    }

    fn fixture(name: &str) -> String {
        format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    /// The lines of each subagent and those of the session itself: what it is, and its text.
    async fn under(name: &str, parent: Option<&str>) -> Vec<(LogKind, String)> {
        let page = read_log(Path::new(&fixture(name)), None).await.unwrap();
        let own = page.lines.iter().filter(|l| l.parent.as_deref() == parent);
        own.map(|l| (l.kind, l.text.clone())).collect()
    }

    #[tokio::test]
    async fn the_steps_and_words_of_a_subagent_name_its_call() {
        let file = "real_subagents_background.jsonl";
        let main = under(file, None).await;
        let agent = |text: &str| (LogKind::Tool, format!("general-purpose: {text}"));
        let begun = (LogKind::Output, "Works in the background.".to_owned());
        assert_eq!(main[0], agent("Set STOCK to 4"));
        assert_eq!(main[1], begun);
        assert_eq!(main[2], agent("Set LIMIT to 6"));
        assert_eq!(main[3], begun);
        assert!(main[4..].iter().all(|l| l.0 == LogKind::Said), "{main:?}");
        for (call, name) in [
            ("toolu_016wRvYM2difpoCjLWsXU7qv", "inventory.py"),
            ("toolu_01CSZDgjxdjmB81J2eFw68MQ", "orders.py"),
        ] {
            let own = under(file, Some(call)).await;
            let kinds: Vec<_> = own.iter().map(|l| l.0).collect();
            use LogKind::{Output, Said, Tool};
            assert_eq!(kinds, [Tool, Output, Tool, Output, Said]);
            assert_eq!((own[0].1.as_str(), own[2].1.as_str()), (name, name));
            assert!(own[4].1.starts_with("I changed"), "{own:?}");
        }
    }

    #[tokio::test]
    async fn a_subagent_that_is_waited_for_gives_back_its_own_words() {
        let main = under("real_subagents_foreground.jsonl", None).await;
        let given: Vec<_> = main.iter().filter(|l| l.0 == LogKind::Output).collect();
        assert_eq!(given.len(), 2);
        for (_, text) in given {
            assert!(
                text.starts_with("I changed `") && !text.contains("agentId"),
                "{text}"
            );
        }
        // Its prompt is a line of the user in its own conversation.
        let file = fixture("real_subagents_foreground.jsonl");
        let lines = read_log(Path::new(&file), None).await.unwrap().lines;
        assert!(lines.iter().all(|l| l.kind != LogKind::You));
    }

    #[test]
    fn a_skill_is_named() {
        let input = json!({ "skill": "lodestone:money-tests" });
        assert_eq!(given("Skill", &input), "lodestone:money-tests");
    }

    #[test]
    fn a_subagent_is_named_by_what_it_is_there_for() {
        let text = |input: Value| given("Agent", &input);
        let what = "cover replay and conflict";
        let input = json!({"subagent_type": "test-writer", "description": what, "prompt": "Go."});
        assert_eq!(text(input.clone()), format!("test-writer: {what}"));
        assert_eq!(given("Task", &input), format!("test-writer: {what}"));
        assert_eq!(text(json!({"description": what, "prompt": "Go."})), what);
        assert_eq!(text(json!({"subagent_type": "test-writer"})), "test-writer");
    }

    #[test]
    fn a_subagent_that_failed_says_so() {
        let ended = |status: &str| {
            let raw = json!({"type": "system", "subtype": "task_notification", "tool_use_id": "sub",
                "status": status, "summary": "It ran out of turns."});
            lines_of(&raw.to_string())
        };
        let failed = ended("failed");
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].kind, LogKind::Error);
        assert_eq!(failed[0].parent.as_deref(), Some("sub"));
        assert_eq!(failed[0].text, "It ran out of turns.");
        assert!(ended("completed").is_empty() && ended("stopped").is_empty());
    }

    #[tokio::test]
    async fn a_page_can_end_between_a_subagent_and_its_steps() {
        let file = fixture("real_subagents_background.jsonl");
        let raw = std::fs::read_to_string(&file).unwrap();
        let first_step = raw
            .lines()
            .position(|l| l.contains("\"name\": \"Read\""))
            .unwrap();
        let begin: usize = raw.lines().take(first_step).map(|l| l.len() + 1).sum();
        let page = read_log(Path::new(&file), Some(begin as u64))
            .await
            .unwrap();
        assert_eq!(page.lines[0].tool.as_deref(), Some("Read"));
        let parent = page.lines[0].parent.as_deref();
        assert_eq!(parent, Some("toolu_016wRvYM2difpoCjLWsXU7qv"));
        let has_it = page.lines.iter().any(|l| l.call.as_deref() == parent);
        assert!(!has_it, "its call is on the page before");
    }

    #[test]
    fn long_texts_are_cut_between_characters() {
        let line = &lines_of(&said(&"é".repeat(MAX_SAID + 9)))[0];
        assert_eq!(line.text.chars().count(), MAX_SAID + 1);
        assert!(line.text.ends_with('…'));
    }
}
