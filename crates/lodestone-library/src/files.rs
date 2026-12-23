//! From the items of a library to the files of a project.

use std::collections::BTreeMap;

use lodestone_domain::library::in_project;
use lodestone_domain::{
    InstructionFile, InstructionSource, ItemBody, LibraryItem, LibraryKind, McpServer,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::form::{plain, Form};
use crate::order::{lookup_text, order_text, Ranked};
use crate::secret::find_secret;

pub(crate) const ORDER_FILE: &str = ".claude/rules/lodestone-order.md";
pub(crate) const LOOKUP_FILE: &str = ".claude/rules/lodestone-lookup.md";
const SETTINGS_FILE: &str = ".claude/settings.json";
const SERVERS_FILE: &str = ".mcp.json";

/// Paths of a rule that mean every file. Claude Code would load such a rule only after the first
/// file, or for `**` at once: without paths it is always there.
const EVERY_FILE: [&str; 4] = ["**", "**/*", "*", "/**"];

/// What the library says about one file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "of", content = "says", rename_all = "snake_case")]
pub enum Content {
    /// The whole file.
    Whole(String),
    /// A part of a file. The rest belongs to the project.
    Part(String),
    /// Values in a JSON file. The rest belongs to the project.
    Values(Value),
}

/// One file that a project gets.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryFile {
    /// Its path from the project's folder, with `/`.
    pub path: String,
    /// What it says.
    pub content: Content,
    /// The ids of the items it is made from. None for a file about all of them.
    pub items: Vec<String>,
}

/// What a project gets from the library.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectFiles {
    /// The files, by path.
    pub files: Vec<LibraryFile>,
    /// What could not become a file, and why, in words for the user.
    pub problems: Vec<String>,
}

/// The files that a project gets from the library of its workspace. `items` is the whole library, also
/// what belongs to other projects. The same items always give the same files.
pub fn project_files(
    items: &[LibraryItem],
    order: &[InstructionSource],
    project_id: &str,
) -> ProjectFiles {
    let mut items = in_project(items, project_id);
    // An order that does not depend on the database, so that nothing changes without a reason.
    items.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    let mut draft = Draft::default();
    for item in items {
        draft.add(item);
    }
    draft.finish(order)
}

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

/// A text or values, with the ids of the items they are from.
#[derive(Default)]
struct Gathered<T> {
    ids: Vec<String>,
    value: T,
}

/// The files while the items are read.
#[derive(Default)]
struct Draft {
    files: BTreeMap<String, LibraryFile>,
    problems: Vec<String>,
    /// Rules for every file, and rules for some.
    whole: Vec<Ranked>,
    scoped: Vec<Ranked>,
    claude: Gathered<Vec<String>>,
    agents: Gathered<Vec<String>>,
    hooks: Gathered<Map<String, Value>>,
    servers: Gathered<Map<String, Value>>,
    /// Files to look things up in, with the names of their items.
    lookup: Vec<(String, String)>,
}

impl Draft {
    fn add(&mut self, item: &LibraryItem) {
        let name = &item.name;
        let slug = match item.body.slug_for(name) {
            Ok(slug) => slug,
            Err(why) => return self.problems.push(why),
        };
        // It is refused when it is saved already. These files are committed, so it is looked at again.
        if let Some(place) = find_secret(&item.body) {
            let why = format!("\"{name}\" is left out: {place} holds a secret.");
            return self.problems.push(why);
        }
        match &item.body {
            ItemBody::Rule {
                paths,
                priority,
                text,
            } => {
                let is_whole = paths.iter().any(|p| EVERY_FILE.contains(&p.as_str()));
                let paths = if is_whole { vec![] } else { both_ways(paths) };
                let rules = match paths.is_empty() {
                    true => &mut self.whole,
                    false => &mut self.scoped,
                };
                rules.push((format!("{slug}.md"), *priority));
                let text = Form::new().list("paths", &paths).with(text);
                self.file(item, format!(".claude/rules/{slug}.md"), text);
            }
            ItemBody::Instructions { file, text } => {
                let part = match file {
                    InstructionFile::Claude => &mut self.claude,
                    InstructionFile::Agents => &mut self.agents,
                };
                part.ids.push(item.id.clone());
                part.value.push(plain(text));
            }
            ItemBody::Agent {
                description,
                model,
                tools,
                text,
            } => {
                let form = Form::new()
                    .field("name", &slug)
                    .field("description", description)
                    .field("model", model.as_deref().unwrap_or_default())
                    .list("tools", tools);
                self.file(item, format!(".claude/agents/{slug}.md"), form.with(text));
            }
            ItemBody::Skill { description, text } => {
                let form = Form::new()
                    .field("name", &slug)
                    .field("description", description);
                let path = format!(".claude/skills/{slug}/SKILL.md");
                self.file(item, path, form.with(text));
            }
            ItemBody::Command {
                description,
                argument_hint,
                text,
            } => {
                let form = Form::new()
                    .field("description", description)
                    .field("argument-hint", argument_hint);
                self.file(item, format!(".claude/commands/{slug}.md"), form.with(text));
            }
            ItemBody::Hook {
                event,
                matcher,
                command,
                timeout_secs,
                status_message,
                known_failures,
            } => {
                if !known_failures.trim().is_empty() {
                    let path = format!(".claude/hooks/{slug}-known-failures.txt");
                    self.file(item, path, plain(known_failures));
                }
                let group = hook(matcher, command, *timeout_secs, status_message);
                let groups = self.hooks.value.entry(event).or_insert_with(|| json!([]));
                if let Value::Array(groups) = groups {
                    groups.push(group);
                }
                self.hooks.ids.push(item.id.clone());
            }
            ItemBody::McpServer { server } => {
                self.servers.value.insert(slug, server_values(server));
                self.servers.ids.push(item.id.clone());
            }
            ItemBody::Context { path, text } => self.look_up(item, path.clone(), text),
            ItemBody::Template { text } => {
                self.look_up(item, format!(".claude/templates/{slug}.md"), text);
            }
            ItemBody::Request { text } => {
                self.look_up(item, format!(".claude/requests/{slug}.http"), text);
            }
        }
    }

    /// Adds a file of one item. Some disks do not tell capitals from small letters.
    fn file(&mut self, item: &LibraryItem, path: String, text: String) -> bool {
        let key = path.to_lowercase();
        if self.files.contains_key(&key) {
            let why = format!(
                "\"{}\" is left out: another item is the file {path} already.",
                item.name
            );
            self.problems.push(why);
            return false;
        }
        let file = LibraryFile {
            path,
            content: Content::Whole(text),
            items: vec![item.id.clone()],
        };
        self.files.insert(key, file);
        true
    }

    /// Adds a file that sessions only hear of, and open when they need it.
    fn look_up(&mut self, item: &LibraryItem, path: String, text: &str) {
        if self.file(item, path.clone(), plain(text)) {
            self.lookup.push((path, item.name.clone()));
        }
    }

    fn finish(mut self, order: &[InstructionSource]) -> ProjectFiles {
        let instructions = !self.claude.value.is_empty() || !self.agents.value.is_empty();
        let mut files: Vec<LibraryFile> = self.files.into_values().collect();
        let mut add = |path: &str, content: Content, items: Vec<String>| {
            files.push(LibraryFile {
                path: path.into(),
                content,
                items,
            });
        };
        if instructions || !self.whole.is_empty() || !self.scoped.is_empty() {
            let text = order_text(order, self.whole, self.scoped);
            add(ORDER_FILE, Content::Whole(text), vec![]);
        }
        if !self.lookup.is_empty() {
            self.lookup.sort();
            let text = lookup_text(&self.lookup);
            add(LOOKUP_FILE, Content::Whole(text), vec![]);
        }
        if !self.claude.value.is_empty() && !self.agents.value.is_empty() {
            // Claude Code reads AGENTS.md only when there is no CLAUDE.md, or when that one names it.
            self.claude.value.insert(0, "@AGENTS.md\n".into());
        }
        for (file, part) in [
            (InstructionFile::Claude, self.claude),
            (InstructionFile::Agents, self.agents),
        ] {
            if !part.value.is_empty() {
                add(
                    file.as_str(),
                    Content::Part(part.value.join("\n")),
                    part.ids,
                );
            }
        }
        for (path, key, values) in [
            (SETTINGS_FILE, "hooks", self.hooks),
            (SERVERS_FILE, "mcpServers", self.servers),
        ] {
            if !values.value.is_empty() {
                let content = Content::Values(json!({ key: values.value }));
                add(path, content, values.ids);
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        ProjectFiles {
            files,
            problems: self.problems,
        }
    }
}

/// The paths of a rule for Claude Code. `[id]` is a set of letters there, but some frameworks have
/// folders that are really named so. Both are meant, as in the scope of a task.
fn both_ways(paths: &[String]) -> Vec<String> {
    let mut both = Vec::new();
    for path in paths {
        both.push(path.clone());
        if path.contains('[') && !path.contains('\\') {
            both.push(path.replace('[', "\\[").replace(']', "\\]"));
        }
    }
    both
}

/// A group of the settings with one hook.
fn hook(matcher: &str, command: &str, timeout_secs: Option<u32>, status_message: &str) -> Value {
    let mut hook = json!({ "type": "command", "command": command });
    if let Some(seconds) = timeout_secs {
        hook["timeout"] = json!(seconds);
    }
    if !status_message.is_empty() {
        hook["statusMessage"] = json!(status_message);
    }
    let mut group = json!({ "hooks": [hook] });
    if !matcher.is_empty() {
        group["matcher"] = json!(matcher);
    }
    group
}

fn server_values(server: &McpServer) -> Value {
    // The names of the fields are Claude Code's own.
    let mut values = json!(server);
    if let Value::Object(fields) = &mut values {
        fields.retain(|_, value| *value != json!([]) && *value != json!({}));
    }
    values
}
