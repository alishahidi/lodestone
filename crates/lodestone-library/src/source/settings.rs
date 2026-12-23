//! Hooks and MCP servers, from the JSON files of Claude Code.

use std::collections::BTreeMap;

use lodestone_domain::{ItemBody, ItemFile, McpServer};
use serde_json::{Map, Value};

use super::claude::text;
use super::names::{note_new_name, title};
use super::tree::{below, Tree};
use super::{Found, Gathered};
use crate::files::HOOKS;

/// The hooks of a file with settings, or of a plugin. Their scripts stand in the folder `folder`.
pub(super) fn hooks(tree: &mut Tree, found: &mut Gathered, place: &str, folder: &str) {
    let Some(file) = object(tree, found, place) else {
        return;
    };
    if !place.ends_with("hooks.json") {
        let others: Vec<&str> = file
            .keys()
            .map(String::as_str)
            .filter(|key| !["hooks", "$schema"].contains(key))
            .collect();
        if !others.is_empty() {
            found.notes.push(format!(
                "Of {place} only the hooks come along. These settings stay where they are: {}.",
                others.join(", ")
            ));
        }
    }
    let Some(events) = file.get("hooks") else {
        return;
    };
    for (event, groups) in events.as_object().into_iter().flatten() {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group["matcher"].as_str().unwrap_or_default();
            // `*` means the same as nothing.
            let matcher = if matcher == "*" { "" } else { matcher };
            for hook in group["hooks"].as_array().into_iter().flatten() {
                match one_hook(tree, folder, event, matcher, hook) {
                    Ok(item) => found.items.push(Found {
                        place: place.to_owned(),
                        ..item
                    }),
                    Err(why) => {
                        let of = if matcher.is_empty() {
                            "every tool"
                        } else {
                            matcher
                        };
                        let note = format!("A hook for {event} ({of}) was left out: {why}.");
                        found.notes.push(note);
                    }
                }
            }
        }
    }
}

fn one_hook(
    tree: &mut Tree,
    folder: &str,
    event: &str,
    matcher: &str,
    hook: &Value,
) -> Result<Found, String> {
    let kind = hook["type"].as_str().unwrap_or("command");
    if kind != "command" {
        return Err(format!("the library has no hooks of the type {kind}"));
    }
    let command = hook["command"].as_str().unwrap_or_default().trim();
    if command.is_empty() {
        return Err("it has no command".into());
    }
    // Without one of these it would do something else.
    let known = ["type", "command", "timeout", "statusMessage"];
    let fields = hook.as_object().into_iter().flatten();
    let others: Vec<&str> = fields
        .map(|(name, _)| name.as_str())
        .filter(|name| !known.contains(name))
        .collect();
    if !others.is_empty() {
        return Err(format!("the library does not have {}", others.join(", ")));
    }
    if command.contains("CLAUDE_PLUGIN_ROOT") {
        return Err("it needs the folder of its plugin".into());
    }
    let (files, notes) = scripts(tree, folder, command);
    let name = match files.first() {
        Some(file) => {
            let name = file.path.rsplit('/').next().unwrap_or_default();
            title(name.split('.').next().unwrap_or_default())
        }
        None => format!("{event} {}", matcher.replace('|', " ")),
    };
    Ok(Found {
        name: name.trim().chars().take(60).collect(),
        body: ItemBody::Hook {
            event: event.to_owned(),
            matcher: matcher.to_owned(),
            command: command.to_owned(),
            timeout_secs: hook["timeout"].as_u64().and_then(|s| u32::try_from(s).ok()),
            status_message: hook["statusMessage"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            known_failures: String::new(),
            files,
        },
        place: String::new(),
        notes,
    })
}

/// The scripts that a command names in `.claude/hooks`, and a note for each that does not come along.
fn scripts(tree: &mut Tree, folder: &str, command: &str) -> (Vec<ItemFile>, Vec<String>) {
    let (mut files, mut notes): (Vec<ItemFile>, _) = (Vec::new(), Vec::new());
    let mut rest = command;
    while let Some(at) = rest.find(HOOKS) {
        let before = &rest[..at];
        rest = &rest[at + HOOKS.len()..];
        let ends = |c: char| c.is_whitespace() || "\"';&|<>()".contains(c);
        let name = &rest[..rest.find(ends).unwrap_or(rest.len())];
        if name.is_empty() || files.iter().any(|f| f.path == name) {
            continue;
        }
        // Another folder than the project's, such as the user's own `~/.claude`.
        let start = before.rsplit(ends).next().unwrap_or_default();
        let is_project = ["", "./", "$CLAUDE_PROJECT_DIR/", "${CLAUDE_PROJECT_DIR}/"];
        // `"$CLAUDE_PROJECT_DIR"/.claude/hooks/x.sh`
        let is_quoted = start == "/" && before.contains("CLAUDE_PROJECT_DIR");
        if !is_project.contains(&start) && !is_quoted {
            notes.push(format!(
                "It starts {start}{HOOKS}{name}, which is only on this computer."
            ));
            continue;
        }
        match tree.file(&below(folder, name), name) {
            Ok(Some(file)) => files.push(file),
            Ok(None) => notes.push(format!("Its script {HOOKS}{name} is not there.")),
            Err(why) => notes.push(why),
        }
    }
    (files, notes)
}

/// The MCP servers of a project or a plugin.
pub(super) fn servers(tree: &mut Tree, found: &mut Gathered, place: &str) {
    let Some(file) = object(tree, found, place) else {
        return;
    };
    // A plugin can leave out the name around them.
    let servers = match file.get("mcpServers") {
        Some(servers) => servers.as_object().cloned().unwrap_or_default(),
        None => file,
    };
    for (name, server) in servers {
        match one_server(&server) {
            Ok((server, mut notes)) => {
                notes.extend(note_new_name(&name));
                found.items.push(Found {
                    name,
                    body: ItemBody::McpServer { server },
                    place: place.to_owned(),
                    notes,
                });
            }
            Err(why) => {
                let note = format!("The MCP server {name} was left out: {why}.");
                found.notes.push(note);
            }
        }
    }
}

fn one_server(server: &Value) -> Result<(McpServer, Vec<String>), String> {
    let Some(fields) = server.as_object() else {
        return Err("it cannot be read".into());
    };
    let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
    let named = |name: &str| -> Result<BTreeMap<String, String>, String> {
        let values = fields.get(name).and_then(Value::as_object);
        let values = values.into_iter().flatten().map(|(name, value)| {
            let value = match value {
                Value::String(text) => text.clone(),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                _ => return Err(format!("the value of {name} is not a text")),
            };
            Ok((name.clone(), value))
        });
        values.collect()
    };
    let kind = text("type").unwrap_or_else(|| "stdio".into());
    let (server, known) = match kind.as_str() {
        "stdio" => {
            let args = fields.get("args").and_then(Value::as_array);
            let args = args.into_iter().flatten().map(|arg| match arg {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            });
            let server = McpServer::Stdio {
                command: text("command").ok_or("it has no command")?,
                args: args.collect(),
                env: named("env")?,
            };
            (server, ["type", "command", "args", "env"])
        }
        "http" | "streamable-http" | "sse" => {
            let url = text("url").ok_or("it has no address")?;
            let headers = named("headers")?;
            let server = match kind == "sse" {
                true => McpServer::Sse { url, headers },
                false => McpServer::Http { url, headers },
            };
            (server, ["type", "url", "headers", "headers"])
        }
        other => return Err(format!("the library has no servers of the type {other}")),
    };
    if server_text(&server).contains("CLAUDE_PLUGIN_ROOT") {
        return Err("it needs the folder of its plugin".into());
    }
    let names = fields.keys().map(String::as_str);
    let others: Vec<&str> = names.filter(|name| !known.contains(name)).collect();
    let notes = match others.is_empty() {
        true => vec![],
        false => vec![format!(
            "The library does not have these fields, so they are left out: {}.",
            others.join(", ")
        )],
    };
    Ok((server, notes))
}

fn server_text(server: &McpServer) -> String {
    serde_json::to_string(server).unwrap_or_default()
}

/// A JSON file. `None` when it is not there, or with a note when it cannot be read.
fn object(tree: &mut Tree, found: &mut Gathered, place: &str) -> Option<Map<String, Value>> {
    let file = text(tree, found, place)?;
    match serde_json::from_str(file.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(object)) => Some(object),
        _ => {
            found.notes.push(format!(
                "{place} was left out: it is not JSON that can be read."
            ));
            None
        }
    }
}
