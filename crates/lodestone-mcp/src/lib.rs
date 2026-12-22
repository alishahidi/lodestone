//! Lodestone's tools for the sessions of Claude Code that work on tasks, as an MCP server on stdio.
//!
//! The protocol is written here and not taken from a library: a server with a few tools needs four
//! messages of it.

mod rpc;
mod tools;

use std::path::Path;

use serde_json::json;

pub use rpc::serve;
pub use tools::Tools;

/// Name of the program that Claude Code starts.
pub const SERVER_PROGRAM: &str = "lodestone-mcp-server";

/// The server's name in Claude Code. Its tools are `mcp__lodestone__...`.
pub const SERVER: &str = "lodestone";

/// The configuration that makes Claude Code start `program` for the task, with the database `db`.
pub fn config(program: &Path, db: &Path, task_id: &str) -> String {
    json!({ "mcpServers": { SERVER: {
        "type": "stdio",
        "command": program,
        "args": [db, task_id],
        // Otherwise its tools have to be searched for, and a session has no tool for that.
        "alwaysLoad": true,
    }}})
    .to_string()
}
