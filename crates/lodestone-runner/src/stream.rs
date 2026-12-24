//! Parser for Claude Code's `--output-format stream-json` lines.
//!
//! Parsing is defensive: unknown fields are ignored, unknown event types and
//! content blocks become [`StreamEvent::Other`], and a line that is not JSON
//! is reported as an error for the caller to log, never a panic.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Token usage reported on one assistant message or on the final result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MessageUsage {
    /// Uncached input tokens.
    pub input_tokens: i64,
    /// Output tokens.
    pub output_tokens: i64,
    /// Tokens read from the prompt cache.
    pub cache_read_tokens: i64,
    /// Tokens written to the prompt cache.
    pub cache_write_tokens: i64,
}

impl MessageUsage {
    fn from_json(v: &Value) -> Self {
        let n = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0);
        Self {
            input_tokens: n("input_tokens"),
            output_tokens: n("output_tokens"),
            cache_read_tokens: n("cache_read_input_tokens"),
            cache_write_tokens: n("cache_creation_input_tokens"),
        }
    }
}

/// The final `result` event of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResultEvent {
    /// `success`, `error_max_turns`, `error_during_execution`, ...
    pub subtype: String,
    /// True when the run failed.
    pub is_error: bool,
    /// Claude's final text, if any.
    pub result: Option<String>,
    /// The answer in the form of the JSON Schema, when the run was given one.
    pub structured_output: Option<Value>,
    /// Error messages, if any.
    pub errors: Vec<String>,
    /// Turns used.
    pub num_turns: Option<u32>,
    /// Session id.
    pub session_id: Option<String>,
    /// Authoritative total usage for the run.
    pub usage: MessageUsage,
    /// What the session has cost in USD, when reported. With `--resume` that includes some or all of
    /// what it cost before.
    pub total_cost_usd: Option<f64>,
    /// What this round of the session cost in USD, subagents included. Older versions do not say it.
    pub round_cost_usd: Option<f64>,
}

/// One typed event from the stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    /// The session started.
    Init {
        /// Session id.
        session_id: Option<String>,
        /// Model that will answer.
        model: Option<String>,
        /// Tools available in the session.
        tools: Vec<String>,
    },
    /// Assistant text.
    Text {
        /// Message id (several events can share it).
        message_id: Option<String>,
        /// The text.
        text: String,
        /// Set when a subagent said it: the call that started the subagent.
        parent_tool_use_id: Option<String>,
    },
    /// The assistant called a tool.
    ToolUse {
        /// Message id.
        message_id: Option<String>,
        /// Tool call id.
        id: String,
        /// Tool name.
        name: String,
        /// Tool input.
        input: Value,
        /// Set when a subagent made the call: the call that started the subagent.
        parent_tool_use_id: Option<String>,
    },
    /// A tool returned.
    ToolResult {
        /// Tool call id.
        tool_use_id: String,
        /// True when the tool reported an error.
        is_error: bool,
        /// Result text (joined when the result has several parts).
        content: String,
        /// Set when a subagent used the tool: the call that started the subagent.
        parent_tool_use_id: Option<String>,
        /// Claude Code's name for this line of the session.
        uuid: Option<String>,
    },
    /// The session has read a message that came on stdin.
    Heard {
        /// The name it was written under.
        uuid: String,
        /// Its text.
        text: String,
    },
    /// Usage reported on an assistant message (latest value for that message).
    MessageUsage {
        /// Message id.
        message_id: String,
        /// Model that produced the message.
        model: Option<String>,
        /// Usage of that message.
        usage: MessageUsage,
        /// Set when a subagent wrote the message: the call that started the subagent.
        parent_tool_use_id: Option<String>,
    },
    /// Subagents that work in the background started or ended.
    Subagents {
        /// How many work now.
        running: u32,
    },
    /// A subagent has ended.
    SubagentEnded {
        /// The call that started it.
        call: String,
        /// What went wrong, when it failed.
        error: Option<String>,
    },
    /// The model is thinking. Its thoughts are not passed on.
    Thinking,
    /// A request to Anthropic failed and is sent again after a pause.
    Retry {
        /// Which try this is, from 1.
        attempt: u32,
        /// How many there are before the run fails.
        max: u32,
        /// The HTTP status of the failure. `None` when there was no connection.
        status: Option<u16>,
    },
    /// What the plan of the user's account still allows.
    PlanLimit {
        /// When it allows something again, in milliseconds since 1970. `None` while requests are answered.
        until: Option<i64>,
    },
    /// The run finished.
    Result(ResultEvent),
    /// Anything else: hook events, rate limit notices, new event types.
    Other {
        /// The `type` (and `subtype`, if any) of the raw event.
        kind: String,
    },
}

/// A line that could not be parsed at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unparseable stream line: {reason}")]
pub struct ParseLineError {
    /// Why parsing failed.
    pub reason: String,
}

/// Parses one stream line into zero or more events. Blank lines yield none.
pub fn parse_line(line: &str) -> Result<Vec<StreamEvent>, ParseLineError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(Vec::new());
    }
    let v: Value = serde_json::from_str(line).map_err(|e| ParseLineError {
        reason: e.to_string(),
    })?;
    let kind = v.get("type").and_then(Value::as_str).unwrap_or_default();
    let subtype = v.get("subtype").and_then(Value::as_str);
    Ok(match (kind, subtype) {
        ("system", Some("init")) => vec![StreamEvent::Init {
            session_id: str_field(&v, "session_id"),
            model: str_field(&v, "model"),
            tools: v
                .get("tools")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
        }],
        ("system", Some("thinking_tokens")) => vec![StreamEvent::Thinking],
        ("system", Some("api_retry")) => vec![StreamEvent::Retry {
            attempt: number(&v, "attempt").unwrap_or(1),
            max: number(&v, "max_retries").unwrap_or(1),
            status: number(&v, "error_status"),
        }],
        ("system", Some("background_tasks_changed")) => vec![StreamEvent::Subagents {
            running: running_subagents(&v),
        }],
        ("system", Some("task_notification")) if v.get("tool_use_id").is_some() => {
            let failed = v.get("status").and_then(Value::as_str) == Some("failed");
            vec![StreamEvent::SubagentEnded {
                call: str_field(&v, "tool_use_id").unwrap_or_default(),
                error: failed.then(|| str_field(&v, "summary").unwrap_or_default()),
            }]
        }
        ("rate_limit_event", _) => plan_limit(&v),
        ("assistant", _) => parse_assistant(&v),
        ("user", _) => parse_user(&v),
        ("result", _) => vec![StreamEvent::Result(parse_result(&v))],
        _ => vec![StreamEvent::Other {
            kind: match subtype {
                Some(s) => format!("{kind}/{s}"),
                None => kind.to_owned(),
            },
        }],
    })
}

/// What a notice about the limits of the account says. One that is not understood stays an unknown event.
fn plan_limit(v: &Value) -> Vec<StreamEvent> {
    let info = v.get("rate_limit_info").unwrap_or(&Value::Null);
    let status = info.get("status").and_then(Value::as_str);
    let ends = info.get("resetsAt").and_then(Value::as_i64);
    match (status, ends) {
        (Some("allowed" | "allowed_warning"), _) => vec![StreamEvent::PlanLimit { until: None }],
        (Some("rejected"), Some(seconds)) => vec![StreamEvent::PlanLimit {
            until: Some(seconds.saturating_mul(1_000)),
        }],
        _ => vec![StreamEvent::Other {
            kind: "rate_limit_event".into(),
        }],
    }
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The subagents among the tasks that run in the background. The others are commands, such as a server
/// that never ends by itself.
fn running_subagents(v: &Value) -> u32 {
    let tasks = v.get("tasks").and_then(Value::as_array);
    let is_agent = |t: &&Value| t.get("task_type").and_then(Value::as_str) == Some("local_agent");
    let count = tasks.map_or(0, |tasks| tasks.iter().filter(is_agent).count());
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn number<T: TryFrom<u64>>(v: &Value, key: &str) -> Option<T> {
    v.get(key).and_then(Value::as_u64)?.try_into().ok()
}

fn parse_assistant(v: &Value) -> Vec<StreamEvent> {
    let Some(msg) = v.get("message") else {
        return vec![StreamEvent::Other {
            kind: "assistant/malformed".into(),
        }];
    };
    let message_id = str_field(msg, "id");
    let parent = str_field(v, "parent_tool_use_id");
    let mut out = Vec::new();
    match msg.get("content").and_then(Value::as_array) {
        Some(blocks) => {
            for b in blocks {
                match b.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = b.get("text").and_then(Value::as_str) {
                            out.push(StreamEvent::Text {
                                message_id: message_id.clone(),
                                text: text.to_owned(),
                                parent_tool_use_id: parent.clone(),
                            });
                        }
                    }
                    Some("tool_use") => out.push(StreamEvent::ToolUse {
                        message_id: message_id.clone(),
                        id: str_field(b, "id").unwrap_or_default(),
                        name: str_field(b, "name").unwrap_or_default(),
                        input: b.get("input").cloned().unwrap_or(Value::Null),
                        parent_tool_use_id: parent.clone(),
                    }),
                    // Thinking and future block types carry nothing we act on.
                    _ => {}
                }
            }
        }
        None => out.push(StreamEvent::Other {
            kind: "assistant/malformed".into(),
        }),
    }
    if let (Some(id), Some(usage)) = (message_id, msg.get("usage")) {
        out.push(StreamEvent::MessageUsage {
            message_id: id,
            model: str_field(msg, "model"),
            usage: MessageUsage::from_json(usage),
            parent_tool_use_id: parent,
        });
    }
    out
}

fn parse_user(v: &Value) -> Vec<StreamEvent> {
    let parent = str_field(v, "parent_tool_use_id");
    // In the conversation of a subagent it is Claude Code that speaks, never the user.
    if parent.is_none() && v.get("isReplay").and_then(Value::as_bool) == Some(true) {
        let content = v.get("message").and_then(|m| m.get("content"));
        return vec![StreamEvent::Heard {
            uuid: str_field(v, "uuid").unwrap_or_default(),
            text: content_text(content),
        }];
    }
    let blocks = v
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array);
    let Some(blocks) = blocks else {
        return Vec::new();
    };
    blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
        .map(|b| StreamEvent::ToolResult {
            tool_use_id: str_field(b, "tool_use_id").unwrap_or_default(),
            is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
            content: content_text(b.get("content")),
            parent_tool_use_id: parent.clone(),
            uuid: str_field(v, "uuid"),
        })
        .collect()
}

/// Flattens a tool result's `content`, which is a string or a list of parts.
pub(crate) fn content_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// What each model did since the result before.
fn models_of_round(v: &Value) -> Option<&serde_json::Map<String, Value>> {
    v.get("model_usage_since_last_result")?.as_object()
}

/// What the main session and its subagents used since the result before. The result's own `usage`
/// leaves the subagents out, although its cost has them.
fn usage_of_all_models(v: &Value) -> Option<MessageUsage> {
    let models = models_of_round(v).filter(|models| !models.is_empty())?;
    let sum = |key: &str| {
        let of_models = models.values().filter_map(|m| m.get(key)?.as_i64());
        of_models.sum::<i64>()
    };
    Some(MessageUsage {
        input_tokens: sum("inputTokens"),
        output_tokens: sum("outputTokens"),
        cache_read_tokens: sum("cacheReadInputTokens"),
        cache_write_tokens: sum("cacheCreationInputTokens"),
    })
}

fn parse_result(v: &Value) -> ResultEvent {
    ResultEvent {
        subtype: str_field(v, "subtype").unwrap_or_default(),
        is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false),
        result: str_field(v, "result"),
        structured_output: v.get("structured_output").filter(|o| !o.is_null()).cloned(),
        errors: v
            .get("errors")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|e| e.as_str().map_or_else(|| e.to_string(), str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        num_turns: number(v, "num_turns"),
        session_id: str_field(v, "session_id"),
        usage: usage_of_all_models(v)
            .or_else(|| v.get("usage").map(MessageUsage::from_json))
            .unwrap_or_default(),
        total_cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
        round_cost_usd: models_of_round(v).map(|models| {
            let costs = models.values().filter_map(|m| m.get("costUSD")?.as_f64());
            costs.fold(0.0, |all, cost| all + cost)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_and_garbage() {
        assert!(parse_line("   ").unwrap().is_empty());
        assert!(parse_line("not json").is_err());
    }

    #[test]
    fn unknown_type_is_other() {
        let ev = parse_line(r#"{"type":"rate_limit_event","x":1}"#).unwrap();
        assert_eq!(
            ev,
            vec![StreamEvent::Other {
                kind: "rate_limit_event".into()
            }]
        );
        let ev = parse_line(r#"{"type":"system","subtype":"hook_started"}"#).unwrap();
        assert_eq!(
            ev,
            vec![StreamEvent::Other {
                kind: "system/hook_started".into()
            }]
        );
    }

    #[test]
    fn assistant_blocks_and_usage() {
        let line = r#"{"type":"assistant","message":{"id":"m1","model":"claude-x","content":[
            {"type":"text","text":"hi"},
            {"type":"thinking","thinking":"..."},
            {"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"a"}}],
            "usage":{"input_tokens":1,"output_tokens":2,"cache_read_input_tokens":3,"cache_creation_input_tokens":4}},
            "parent_tool_use_id":null}"#;
        let ev = parse_line(line).unwrap();
        assert_eq!(ev.len(), 3);
        assert!(matches!(&ev[0], StreamEvent::Text { text, .. } if text == "hi"));
        assert!(matches!(&ev[1], StreamEvent::ToolUse { name, .. } if name == "Read"));
        assert_eq!(
            ev[2],
            StreamEvent::MessageUsage {
                message_id: "m1".into(),
                model: Some("claude-x".into()),
                usage: MessageUsage {
                    input_tokens: 1,
                    output_tokens: 2,
                    cache_read_tokens: 3,
                    cache_write_tokens: 4
                },
                parent_tool_use_id: None,
            }
        );
    }

    #[test]
    fn tool_result_with_parts() {
        let line = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","is_error":true,
            "content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}]},
            "parent_tool_use_id":"p","uuid":"u"}"#;
        let ev = parse_line(line).unwrap();
        assert_eq!(
            ev,
            vec![StreamEvent::ToolResult {
                tool_use_id: "t".into(),
                is_error: true,
                content: "a\nb".into(),
                parent_tool_use_id: Some("p".into()),
                uuid: Some("u".into()),
            }]
        );
    }

    #[test]
    fn what_a_subagent_does_names_the_call_that_started_it() {
        let own = |line: serde_json::Value| parse_line(&line.to_string()).unwrap();
        let said = own(
            serde_json::json!({"type": "assistant", "parent_tool_use_id": "sub",
            "message": {"id": "m", "content": [{"type": "text", "text": "hi"}], "usage": {}}}),
        );
        assert!(
            matches!(&said[0], StreamEvent::Text { parent_tool_use_id: Some(p), .. } if p == "sub")
        );
        assert!(
            matches!(&said[1], StreamEvent::MessageUsage { parent_tool_use_id: Some(p), .. } if p == "sub")
        );
        let result = serde_json::json!({"type": "tool_result", "tool_use_id": "t", "content": "x"});
        let got = own(
            serde_json::json!({"type": "user", "parent_tool_use_id": "sub", "uuid": "u-1",
            "message": {"content": [result]}}),
        );
        assert_eq!(
            got,
            vec![StreamEvent::ToolResult {
                tool_use_id: "t".into(),
                is_error: false,
                content: "x".into(),
                parent_tool_use_id: Some("sub".into()),
                uuid: Some("u-1".into()),
            }]
        );
    }

    #[test]
    fn the_prompt_of_a_subagent_is_not_from_the_user() {
        for replay in [false, true] {
            for content in [
                serde_json::json!("Look."),
                serde_json::json!([{"type": "text", "text": "Look."}]),
            ] {
                let line = serde_json::json!({"type": "user", "parent_tool_use_id": "sub",
                    "isReplay": replay, "message": {"content": content}});
                assert_eq!(parse_line(&line.to_string()).unwrap(), []);
            }
        }
    }

    #[test]
    fn a_command_in_the_background_is_no_subagent() {
        let line = r#"{"type":"system","subtype":"background_tasks_changed","tasks":[
            {"task_id":"a","task_type":"local_agent"},{"task_id":"b","task_type":"local_bash"}]}"#;
        assert_eq!(
            parse_line(line).unwrap(),
            [StreamEvent::Subagents { running: 1 }]
        );
    }

    #[test]
    fn a_result_counts_every_model() {
        let line = r#"{"type":"result","subtype":"success","is_error":false,
            "usage":{"input_tokens":4,"output_tokens":10},
            "model_usage_since_last_result":{
                "claude-sonnet-5-6":{"inputTokens":4,"outputTokens":10,"cacheReadInputTokens":100,"cacheCreationInputTokens":7},
                "claude-haiku-5-5":{"inputTokens":6,"outputTokens":20,"cacheReadInputTokens":300,"cacheCreationInputTokens":1}}}"#;
        let ev = parse_line(line).unwrap();
        let StreamEvent::Result(r) = &ev[0] else {
            panic!("not a result")
        };
        let all = MessageUsage {
            input_tokens: 10,
            output_tokens: 30,
            cache_read_tokens: 400,
            cache_write_tokens: 8,
        };
        assert_eq!(r.usage, all);
    }

    #[test]
    fn result_event() {
        let line = r#"{"type":"result","subtype":"error_max_turns","is_error":true,"result":null,
            "errors":["Reached maximum number of turns (1)"],"num_turns":2,"session_id":"s",
            "total_cost_usd":0.5,"usage":{"input_tokens":4,"output_tokens":164}}"#;
        let ev = parse_line(line).unwrap();
        let StreamEvent::Result(r) = &ev[0] else {
            panic!("not a result")
        };
        assert_eq!(r.subtype, "error_max_turns");
        assert!(r.is_error);
        assert_eq!(r.errors, ["Reached maximum number of turns (1)"]);
        assert_eq!(r.usage.output_tokens, 164);
        assert_eq!(r.total_cost_usd, Some(0.5));
    }

    #[test]
    fn a_structured_answer_is_kept() {
        let line = r#"{"type":"result","subtype":"success","is_error":false,"result":"{\"size\":\"small\"}",
            "structured_output":{"size":"small"}}"#;
        let ev = parse_line(line).unwrap();
        let StreamEvent::Result(r) = &ev[0] else {
            panic!("not a result")
        };
        assert_eq!(
            r.structured_output,
            Some(serde_json::json!({"size": "small"}))
        );
    }
}
