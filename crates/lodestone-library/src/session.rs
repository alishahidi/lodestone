//! What a session of Lodestone gets from the library at once, without a file in the project.

use std::path::Path;

use lodestone_domain::library::{in_project, tag};
use lodestone_domain::{ItemBody, LibraryItem, LibraryKind};
use lodestone_files::{at, make_executable, FileError};
use serde_json::{json, Map, Value};

use crate::files::{project_files, Content, LibraryFile, SERVERS_FILE};

/// How Claude Code names what comes from here: `lodestone:migration-writer`.
const PLUGIN: &str = "lodestone";

/// The MCP servers that a session in the project gets from the library, by name, as Claude Code writes them.
/// Lodestone's sessions do not read `.mcp.json`: it could be from a stranger, and the library is the
/// user's own.
pub fn session_servers(items: &[LibraryItem], project_id: &str) -> Map<String, Value> {
    let is_server = |i: &&LibraryItem| i.body.kind() == LibraryKind::McpServer;
    // An item that replaces another one is of the same kind, so none is missed.
    let servers: Vec<LibraryItem> = items.iter().filter(is_server).cloned().collect();
    let made = project_files(&servers, &[], project_id);
    let file = made.files.into_iter().find(|f| f.path == SERVERS_FILE);
    match file.map(|f| f.content) {
        Some(Content::Values(mut values)) => match values["mcpServers"].take() {
            Value::Object(servers) => servers,
            _ => Map::new(),
        },
        _ => Map::new(),
    }
}

/// The skills for one task.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionSkills {
    files: Vec<LibraryFile>,
    in_project: bool,
}

impl SessionSkills {
    /// Finds the skills whose tags the task has. A skill without tags is in the project's folder already.
    pub fn for_task(items: &[LibraryItem], project_id: &str, tags: &[String]) -> Self {
        let tags: Vec<String> = tags.iter().map(|t| tag(t)).collect();
        let mut chosen = Vec::new();
        let mut is_there = false;
        for item in in_project(items, project_id) {
            let wants = item.body.tags();
            is_there |= match item.body.kind() {
                LibraryKind::Skill => wants.is_empty(),
                kind => kind == LibraryKind::Command,
            };
            if wants.iter().any(|t| tags.contains(t)) {
                let mut item = item.clone();
                if let ItemBody::Skill { tags, .. } = &mut item.body {
                    tags.clear();
                }
                item.overrides_id = None;
                chosen.push(item);
            }
        }
        Self {
            files: project_files(&chosen, &[], project_id).files,
            in_project: is_there,
        }
    }

    /// Whether the task has skills of its own.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Whether the session needs the tool that opens skills: for those of the task, or for those that the
    /// library gives its project.
    pub fn need_tool(&self) -> bool {
        self.in_project || !self.is_empty()
    }

    /// Writes the skills into an empty folder of Lodestone, as a plugin for `--plugin-dir`.
    pub fn write(&self, folder: &Path) -> Result<(), FileError> {
        let about = json!({
            "name": PLUGIN,
            "description": "Skills of the library for this task.",
            "version": "1.0.0",
        });
        put(
            &folder.join(".claude-plugin/plugin.json"),
            &about.to_string(),
        )?;
        for file in &self.files {
            let Content::Whole(text) = &file.content else {
                continue;
            };
            let place = folder.join(file.path.trim_start_matches(".claude/"));
            put(&place, text)?;
            if file.executable {
                make_executable(&place)?;
            }
        }
        Ok(())
    }
}

fn put(path: &Path, text: &str) -> Result<(), FileError> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(at(folder))?;
    }
    lodestone_files::write(path, text)
}
