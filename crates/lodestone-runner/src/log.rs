//! The log of a run, for people: what Claude Code said, which tools it used, and what came of them.

use std::io::SeekFrom;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, BufReader};

use crate::stream::{parse_line, StreamEvent};

/// Bytes after which a page ends. Without a place to start, a log is read from this far before its
/// end: a long one is not worth the wait.
const PAGE: u64 = 512 * 1024;
/// Most characters of what a tool was given or gave back.
const MAX_TEXT: usize = 300;
/// Most characters of what Claude Code said at once.
const MAX_SAID: usize = 4_000;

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
    /// A subagent did it.
    pub nested: bool,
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
    let at = serde_json::from_str::<Value>(raw).ok().and_then(|v| {
        let at = v.get("timestamp").or_else(|| v.get("written_at"));
        at.and_then(Value::as_str).map(str::to_owned)
    });
    let lines = events.into_iter().filter_map(line_of);
    lines
        .map(|line| LogLine {
            at: at.clone(),
            ..line
        })
        .collect()
}

fn line_of(event: StreamEvent) -> Option<LogLine> {
    let line = |kind, text| LogLine {
        at: None,
        kind,
        tool: None,
        call: None,
        nested: false,
        text,
    };
    let line = match event {
        StreamEvent::Text { text, .. } => line(LogKind::Said, short(&text, MAX_SAID)),
        StreamEvent::Heard { text, .. } => line(LogKind::You, short(&text, MAX_SAID)),
        StreamEvent::ToolUse {
            id,
            name,
            input,
            parent_tool_use_id,
            ..
        } => LogLine {
            call: Some(id),
            nested: parent_tool_use_id.is_some(),
            text: given(&input),
            tool: Some(name),
            ..line(LogKind::Tool, String::new())
        },
        StreamEvent::ToolResult {
            tool_use_id,
            is_error,
            content,
            ..
        } => LogLine {
            call: Some(tool_use_id),
            ..line(
                if is_error {
                    LogKind::Error
                } else {
                    LogKind::Output
                },
                short(&content, MAX_TEXT),
            )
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

/// What a tool works on: the file's name, or the first text that says it.
fn given(input: &Value) -> String {
    let text = |key: &str| input.get(key).and_then(Value::as_str);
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

    #[test]
    fn long_texts_are_cut_between_characters() {
        let line = &lines_of(&said(&"é".repeat(9_000)))[0];
        assert_eq!(line.text.chars().count(), MAX_SAID + 1);
        assert!(line.text.ends_with('…'));
    }
}
