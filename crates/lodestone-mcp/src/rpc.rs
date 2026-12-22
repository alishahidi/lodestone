//! The part of the Model Context Protocol that a server with tools needs: JSON-RPC, one message on
//! each line. Checked with Claude Code 2.1.355.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;
use tokio::task::{AbortHandle, JoinSet};

use crate::tools::{definitions, Tools, INSTRUCTIONS};

/// The version of the protocol for a client that names none.
const PROTOCOL: &str = "2025-06-18";

const PARSE_ERROR: i32 = -32700;
const UNKNOWN_METHOD: i32 = -32601;

/// Answers the messages on `input` until it ends. Calls are answered side by side: one that waits
/// for the user must not hold up the others.
pub async fn serve(
    input: impl AsyncRead + Unpin,
    output: impl AsyncWrite + Unpin + Send + 'static,
    tools: Tools,
) -> std::io::Result<()> {
    let tools = Arc::new(tools);
    let output = Arc::new(Mutex::new(output));
    let mut lines = BufReader::new(input).lines();
    let mut calls = JoinSet::new();
    let mut open: HashMap<String, AbortHandle> = HashMap::new();
    while let Some(line) = lines.next_line().await? {
        while calls.try_join_next().is_some() {}
        open.retain(|_, call| !call.is_finished());
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            if !line.trim().is_empty() {
                let error = json!({ "code": PARSE_ERROR, "message": "This is not JSON." });
                write(
                    &output,
                    &json!({ "jsonrpc": "2.0", "id": null, "error": error }),
                )
                .await?;
            }
            continue;
        };
        let method = message["method"].as_str().unwrap_or_default().to_owned();
        let Some(id) = message.get("id").filter(|id| !id.is_null()).cloned() else {
            if method == "notifications/cancelled" {
                let id = message["params"]["requestId"].to_string();
                if let Some(call) = open.remove(&id) {
                    call.abort();
                }
            }
            continue;
        };
        let key = id.to_string();
        let (tools, output) = (Arc::clone(&tools), Arc::clone(&output));
        let call = calls.spawn(async move {
            let answer = match answer(&method, &message["params"], &tools).await {
                Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                None => {
                    let message = format!("Lodestone does not know {method}.");
                    let error = json!({ "code": UNKNOWN_METHOD, "message": message });
                    json!({ "jsonrpc": "2.0", "id": id, "error": error })
                }
            };
            // It fails when Claude Code is gone, and then nobody waits for it.
            let _ = write(&output, &answer).await;
        });
        open.insert(key, call);
    }
    Ok(())
}

async fn write(output: &Mutex<impl AsyncWrite + Unpin>, message: &Value) -> std::io::Result<()> {
    let mut output = output.lock().await;
    output.write_all(format!("{message}\n").as_bytes()).await?;
    output.flush().await
}

/// The result of a request. `None` for one that is not known.
async fn answer(method: &str, params: &Value, tools: &Tools) -> Option<Value> {
    Some(match method {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "lodestone", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCTIONS,
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": definitions() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            if name == "permission" {
                // Claude Code reads exactly this form, and nothing else beside it.
                let text = tools.permission(&params["arguments"]).await.to_string();
                return Some(json!({ "content": [{ "type": "text", "text": text }] }));
            }
            let (text, is_error) = match tools.call(name, &params["arguments"]).await {
                Ok(text) => (text, false),
                Err(why) => (why, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
        }
        _ => return None,
    })
}
