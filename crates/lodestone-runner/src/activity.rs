//! What Claude Code is doing at a moment of a run, for people who wait for it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::stream::StreamEvent;

/// Most characters of a command or a pattern that are passed on.
const MAX_DETAIL: usize = 60;

/// What Claude Code is doing now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Activity {
    /// Working on its next step.
    Thinking,
    /// Reading a file.
    Reading {
        /// The file's name, without its folder.
        file: String,
    },
    /// Looking for files or text.
    Searching {
        /// The pattern.
        pattern: String,
    },
    /// Changing a file.
    Editing {
        /// The file's name, without its folder.
        file: String,
    },
    /// Running a command.
    Running {
        /// The start of its first line.
        command: String,
    },
    /// Using another tool.
    Using {
        /// The tool.
        tool: String,
    },
    /// Handing in its answer.
    Answering,
    /// Waiting to ask Anthropic again, after a request that failed.
    Retrying {
        /// Which try this is, from 1.
        attempt: u32,
        /// How many there are before it gives up.
        max: u32,
        /// The HTTP status of the failure. `None` when there was no connection.
        status: Option<u16>,
    },
}

impl Activity {
    /// What is going on after this event. `None` when it says nothing about that.
    pub fn after(event: &StreamEvent) -> Option<Self> {
        match event {
            StreamEvent::ToolUse { name, input, .. } => Some(Self::of_tool(name, input)),
            StreamEvent::Retry {
                attempt,
                max,
                status,
            } => Some(Self::Retrying {
                attempt: *attempt,
                max: *max,
                status: *status,
            }),
            StreamEvent::Init { .. }
            | StreamEvent::Text { .. }
            | StreamEvent::ToolResult { .. }
            | StreamEvent::Thinking => Some(Self::Thinking),
            StreamEvent::MessageUsage { .. }
            | StreamEvent::Subagents { .. }
            | StreamEvent::SubagentEnded { .. }
            | StreamEvent::Heard { .. }
            | StreamEvent::Result(_)
            | StreamEvent::PlanLimit { .. }
            | StreamEvent::Other { .. } => None,
        }
    }

    fn of_tool(name: &str, input: &Value) -> Self {
        let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default();
        match name {
            "Read" => Self::Reading {
                file: file_name(text("file_path")),
            },
            "Glob" | "Grep" => Self::Searching {
                pattern: short(text("pattern")),
            },
            "Edit" | "MultiEdit" | "Write" => Self::Editing {
                file: file_name(text("file_path")),
            },
            "Bash" => Self::Running {
                command: short(text("command")),
            },
            "StructuredOutput" => Self::Answering,
            _ => Self::Using { tool: name.into() },
        }
    }
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or_default().into()
}

/// The first line, cut when it is long.
fn short(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    if line.chars().count() <= MAX_DETAIL {
        return line.into();
    }
    let start: String = line.chars().take(MAX_DETAIL - 1).collect();
    format!("{}…", start.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::parse_line;
    use serde_json::json;

    fn after(line: &Value) -> Option<Activity> {
        let events = parse_line(&line.to_string()).unwrap();
        events.iter().filter_map(Activity::after).next_back()
    }

    fn tool(name: &str, input: Value) -> Activity {
        let block = json!({"type": "tool_use", "id": "t", "name": name, "input": input});
        after(
            &json!({"type": "assistant", "message": {"id": "m", "content": [block], "usage": {}}}),
        )
        .unwrap()
    }

    #[test]
    fn a_tool_is_told_by_what_it_works_on() {
        let reading = |file: &str| Activity::Reading { file: file.into() };
        for path in [
            "/home/you/billing-api/invoice.py",
            r"C:\billing-api\invoice.py",
        ] {
            assert_eq!(
                tool("Read", json!({"file_path": path})),
                reading("invoice.py")
            );
        }
        assert_eq!(
            tool("Bash", json!({"command": "pytest -q\nrm x"})),
            Activity::Running {
                command: "pytest -q".into()
            }
        );
        assert_eq!(tool("StructuredOutput", json!({})), Activity::Answering);
        let other = Activity::Using {
            tool: "TodoWrite".into(),
        };
        assert_eq!(tool("TodoWrite", json!(null)), other);
    }

    #[test]
    fn a_long_command_is_cut_between_characters() {
        let Activity::Running { command } = tool("Bash", json!({"command": "é".repeat(200)}))
        else {
            panic!("not a command")
        };
        assert_eq!(command.chars().count(), MAX_DETAIL);
        assert!(command.ends_with('…'));
    }

    /// Recorded from Claude Code 2.1.355 without a network.
    #[test]
    fn a_lost_connection_is_noticed_and_so_is_its_end() {
        let lost = json!({"type": "system", "subtype": "api_retry", "attempt": 2, "max_retries": 10,
            "retry_delay_ms": 1131, "error_status": null, "error": "unknown"});
        let retrying = |status| Activity::Retrying {
            attempt: 2,
            max: 10,
            status,
        };
        assert_eq!(after(&lost), Some(retrying(None)));
        let mut busy = lost;
        busy["error_status"] = json!(529);
        assert_eq!(after(&busy), Some(retrying(Some(529))));
        let thinking = json!({"type": "system", "subtype": "thinking_tokens"});
        assert_eq!(after(&thinking), Some(Activity::Thinking));
        assert_eq!(after(&json!({"type": "rate_limit_event"})), None);
    }
}
