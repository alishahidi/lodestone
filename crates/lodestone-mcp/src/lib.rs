//! Lodestone's tools for the sessions of Claude Code that work on tasks, as an MCP server on stdio.
//!
//! The protocol is written here and not taken from a library: a server with a few tools needs four
//! messages of it.

mod permission;
mod rpc;
mod tools;

use std::path::Path;

use serde_json::{json, Map, Value};

use permission::CALL_LIMIT;

pub use rpc::serve;
pub use tools::Tools;

/// Name of the program that Claude Code starts.
pub const SERVER_PROGRAM: &str = "lodestone-mcp-server";

/// The server's name in Claude Code. Its tools are `mcp__lodestone__...`.
pub const SERVER: &str = "lodestone";

/// The tool that Claude Code asks before it does what only the user can judge.
pub const PERMISSION_TOOL: &str = "mcp__lodestone__permission";

/// The configuration that makes Claude Code start `program` for the task, with the database `db` and
/// the guard's `rules` of the session. The session also gets the servers in `others`, by name.
pub fn config(
    program: &Path,
    db: &Path,
    task_id: &str,
    rules: &Path,
    mut others: Map<String, Value>,
) -> String {
    let own = json!({
        "type": "stdio",
        "command": program,
        "args": [json!(db), json!(task_id), json!(rules)],
        // Otherwise its tools have to be searched for, and a session has no tool for that.
        "alwaysLoad": true,
        // In milliseconds. A question to the user ends before this.
        "timeout": CALL_LIMIT.as_millis() as u64,
    });
    // Nobody else can be asked in its place whether a command may run.
    others.insert(SERVER.to_owned(), own);
    json!({ "mcpServers": others }).to_string()
}
