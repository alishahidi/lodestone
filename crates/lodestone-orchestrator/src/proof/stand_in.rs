//! A stand-in for the model: a server on this computer that speaks just enough of the Messages API. It
//! tells whoever asks to use some tools, and keeps what comes back.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};

/// Most bytes of one request. Claude Code sends about 100 KB.
const MAX_REQUEST: u64 = 16 * 1024 * 1024;

/// A tool that the model wants to use.
#[derive(Debug, Clone)]
pub(super) struct Call {
    pub(super) tool: &'static str,
    pub(super) input: Value,
}

/// The name of a tool, and what came back from it.
type Told = Vec<(&'static str, String)>;

/// The server. It ends when this is dropped.
#[derive(Debug)]
pub(super) struct StandIn {
    port: u16,
    told: Arc<Mutex<Option<Told>>>,
    serving: JoinHandle<()>,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

impl StandIn {
    /// Starts one that wants these tools used.
    pub(super) async fn start(calls: Vec<Call>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let told = Arc::default();
        let (calls, keep) = (Arc::new(calls), Arc::clone(&told));
        let serving = tokio::spawn(async move {
            // They end with the server.
            let mut open = JoinSet::new();
            while let Ok((stream, _)) = listener.accept().await {
                let (calls, told) = (Arc::clone(&calls), Arc::clone(&keep));
                open.spawn(async move {
                    if let Err(e) = serve(stream, &calls, &told).await {
                        tracing::debug!(error = %e, "a request to the stand-in failed");
                    }
                });
            }
        });
        Ok(Self {
            port,
            told,
            serving,
        })
    }

    /// Where it listens.
    pub(super) fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// What came back from the tools, once they were used.
    pub(super) fn told(&self) -> Option<Told> {
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        told.clone()
    }
}

/// Answers one request and closes the connection.
async fn serve(
    mut stream: TcpStream,
    calls: &[Call],
    told: &Mutex<Option<Told>>,
) -> io::Result<()> {
    let (reader, mut writer) = stream.split();
    let mut reader = BufReader::new(reader).take(MAX_REQUEST);
    let mut first = String::new();
    reader.read_line(&mut first).await?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).await?;
        let Some((name, value)) = line.split_once(':') else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = Vec::new();
    reader.take(length).read_to_end(&mut body).await?;

    let path = first.split_whitespace().nth(1).unwrap_or_default();
    let path = path.split('?').next().unwrap_or_default();
    let request = serde_json::from_slice::<Value>(&body);
    let (status, kind, text) = match request {
        Ok(request) if first.starts_with("POST ") && path.ends_with("/v1/messages") => {
            let answer = answer(&request, calls, told);
            ("200 OK", "text/event-stream", answer)
        }
        _ if first.starts_with("HEAD ") => ("200 OK", "text/plain", String::new()),
        _ => ("404 Not Found", "text/plain", String::new()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        text.len()
    );
    writer.write_all(head.as_bytes()).await?;
    writer.write_all(text.as_bytes()).await?;
    writer.shutdown().await
}

/// The id of a call. What comes back from it has the same.
fn id_of(at: usize) -> String {
    format!("toolu_{at}")
}

/// Wants the tools used. When it is told how that went, it keeps that and is content.
fn answer(request: &Value, calls: &[Call], told: &Mutex<Option<Told>>) -> String {
    let results = results_in(request);
    let came_back: Told = calls
        .iter()
        .enumerate()
        .filter_map(|(at, call)| {
            let result = results.iter().find(|r| r["tool_use_id"] == id_of(at))?;
            Some((call.tool, text_of(&result["content"])))
        })
        .collect();
    let has_tools = request["tools"].as_array().is_some_and(|t| !t.is_empty());
    let blocks: Vec<(Value, Value)> = if came_back.is_empty() && has_tools {
        let wants = calls.iter().enumerate().map(|(at, call)| {
            let block =
                json!({ "type": "tool_use", "id": id_of(at), "name": call.tool, "input": {} });
            let input = call.input.to_string();
            (
                block,
                json!({ "type": "input_json_delta", "partial_json": input }),
            )
        });
        wants.collect()
    } else {
        if !came_back.is_empty() {
            *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(came_back);
        }
        let words = json!({ "type": "text_delta", "text": "ok" });
        vec![(json!({ "type": "text", "text": "" }), words)]
    };
    message(&request["model"], &blocks)
}

/// The results of tools in the conversation so far.
fn results_in(request: &Value) -> Vec<&Value> {
    let messages = request["messages"].as_array().into_iter().flatten();
    let blocks = messages.filter_map(|m| m["content"].as_array()).flatten();
    blocks.filter(|b| b["type"] == "tool_result").collect()
}

/// The words of a result, which is a text or a list of blocks.
fn text_of(content: &Value) -> String {
    let texts = content.as_array().into_iter().flatten();
    let texts: Vec<&str> = texts.filter_map(|block| block["text"].as_str()).collect();
    content
        .as_str()
        .map_or_else(|| texts.join("\n"), Into::into)
}

/// A message as a stream of events.
fn message(model: &Value, blocks: &[(Value, Value)]) -> String {
    let uses_tools = blocks.iter().any(|(block, _)| block["type"] == "tool_use");
    let reason = if uses_tools { "tool_use" } else { "end_turn" };
    let mut events = vec![json!({ "type": "message_start", "message": {
        "id": "msg_lodestone", "type": "message", "role": "assistant", "model": model, "content": [],
        "stop_reason": null, "stop_sequence": null, "usage": { "input_tokens": 1, "output_tokens": 1 },
    }})];
    for (index, (block, delta)) in blocks.iter().enumerate() {
        events.extend([
            json!({ "type": "content_block_start", "index": index, "content_block": block }),
            json!({ "type": "content_block_delta", "index": index, "delta": delta }),
            json!({ "type": "content_block_stop", "index": index }),
        ]);
    }
    events.extend([
        json!({ "type": "message_delta", "usage": { "output_tokens": 1 },
                "delta": { "stop_reason": reason, "stop_sequence": null } }),
        json!({ "type": "message_stop" }),
    ]);
    let line = |event: &Value| {
        let kind = event["type"].as_str().unwrap_or_default();
        format!("event: {kind}\ndata: {event}\n\n")
    };
    events.iter().map(line).collect()
}
