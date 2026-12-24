//! What a session of Lodestone gets from the library at once, without a file in the project.

use std::path::{Path, PathBuf};

use lodestone_domain::library::{in_project, tag, PathRule};
use lodestone_domain::{InstructionSource, ItemBody, LibraryItem, LibraryKind};
use lodestone_files::{at, make_executable, FileError};
use serde_json::{json, Map, Value};

use crate::apply::{ProjectLibrary, Result};
use crate::files::{
    project_files, Content, LibraryFile, HOOKS, LOOKUP_FILE, SERVERS_FILE, SETTINGS_FILE,
};
use crate::form::split_rule;
use crate::look::{look, names_agents, read_file, AGENTS_FILE, CLAUDE_FILE};
use crate::order::lookup_text;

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

/// The folder of the documents, below that of the session.
const DOCUMENTS: &str = "documents";
/// The file with what the session is told from its start.
const TOLD_FILE: &str = "instructions.md";
/// Where rules stand in a project.
const RULES: &str = ".claude/rules/";

/// What the library gives to one session. Nothing of it is written into the project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionLibrary {
    /// What it is told from the start: the file it would stand in, and the text.
    told: Vec<(String, String)>,
    path_rules: Vec<PathRule>,
    /// Skills, agents, commands and the scripts of hooks.
    plugin: Vec<LibraryFile>,
    hooks: Map<String, Value>,
    /// Files to look things up in, with the names of their items.
    documents: Vec<(LibraryFile, String)>,
    /// The same, for those that the project's folder has.
    known: Vec<(String, String)>,
    has_skill: bool,
}

/// Where the parts of a [`SessionLibrary`] are for Claude Code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    /// For `--append-system-prompt-file`.
    pub instructions: Option<PathBuf>,
    /// For `--plugin-dir`.
    pub plugin: Option<PathBuf>,
    /// For `--add-dir`.
    pub documents: Option<PathBuf>,
}

impl SessionLibrary {
    /// What a session in the project gets, when it reads no file of the project by itself. Skills with tags are only for a
    /// task with one of them.
    pub fn new(
        items: &[LibraryItem],
        order: &[InstructionSource],
        project_id: &str,
        tags: &[String],
    ) -> Self {
        Self::beside(items, order, project_id, tags, &|_| false, &Value::Null)
    }

    /// The same for a session that reads what is in its folder. `is_there` says which files it gets from there, and
    /// `hooks` are those of the settings there. Nothing is given twice.
    fn beside(
        items: &[LibraryItem],
        order: &[InstructionSource],
        project_id: &str,
        tags: &[String],
        is_there: &dyn Fn(&str) -> bool,
        hooks: &Value,
    ) -> Self {
        let tags: Vec<String> = tags.iter().map(|t| tag(t)).collect();
        let mut chosen = Vec::new();
        for item in in_project(items, project_id) {
            let mut item = item.clone();
            // Which one counts in this project is decided already.
            item.overrides_id = None;
            if let ItemBody::Skill { tags: wants, .. } = &mut item.body {
                if wants.iter().any(|t| tags.contains(t)) {
                    wants.clear();
                }
            }
            chosen.push(item);
        }
        let has = |kind: LibraryKind, file: &LibraryFile| {
            let of = |i: &&LibraryItem| file.items.contains(&i.id) && i.body.kind() == kind;
            chosen.iter().find(of)
        };
        let mut made = Self::default();
        let mut scripts = Vec::new();
        for file in project_files(&chosen, order, project_id).files {
            let is_there = is_there(&file.path);
            let document = [
                LibraryKind::Context,
                LibraryKind::Template,
                LibraryKind::Request,
            ]
            .into_iter()
            .find_map(|kind| has(kind, &file));
            made.has_skill |= has(LibraryKind::Skill, &file).is_some()
                || has(LibraryKind::Command, &file).is_some();
            match &file.content {
                _ if file.path == SERVERS_FILE || file.path == LOOKUP_FILE => {}
                Content::Values(values) if file.path == SETTINGS_FILE => {
                    made.hooks = without(&values["hooks"], hooks);
                }
                _ if document.is_some() => {
                    let name = document.map(|d| d.name.clone()).unwrap_or_default();
                    match is_there {
                        true => made.known.push((file.path.clone(), name)),
                        false => made.documents.push((file, name)),
                    }
                }
                _ if file.path.starts_with(HOOKS) => scripts.push(file),
                _ if is_there => {}
                Content::Whole(text) if file.path.starts_with(RULES) => {
                    let name = file.path.trim_start_matches(RULES).to_owned();
                    match split_rule(text) {
                        (Some(paths), text) if !paths.is_empty() => {
                            let text = text.to_owned();
                            made.path_rules.push(PathRule { name, paths, text });
                        }
                        (_, text) => made.told.push((name, text.to_owned())),
                    }
                }
                Content::Part(text) => {
                    // It only leads to the other file, and both are given.
                    let lines = text.lines().filter(|l| l.trim() != "@AGENTS.md");
                    let text = lines.collect::<Vec<_>>().join("\n");
                    made.told.push((file.path.clone(), text));
                }
                _ => made.plugin.push(file),
            }
        }
        if !made.hooks.is_empty() {
            for script in &scripts {
                move_script(&mut made.hooks, &script.path);
            }
            made.plugin.extend(scripts);
        }
        made
    }

    /// Whether the library has nothing for the session.
    pub fn is_empty(&self) -> bool {
        self.path_rules.is_empty() && self.writes_nothing()
    }

    fn writes_nothing(&self) -> bool {
        self.told.is_empty()
            && !self.has_plugin()
            && self.documents.is_empty()
            && self.known.is_empty()
    }

    fn has_plugin(&self) -> bool {
        !self.plugin.is_empty() || !self.hooks.is_empty()
    }

    /// Whether the session needs the tool that opens skills.
    pub fn need_tool(&self) -> bool {
        self.has_skill
    }

    /// The rules for certain paths. The session gets each when it uses such a file.
    pub fn path_rules(&self) -> &[PathRule] {
        &self.path_rules
    }

    /// What the session is told from its start. `documents` is where the files are that it can look things up in.
    pub fn told(&self, documents: &Path) -> Option<String> {
        let place = |(file, name): &(LibraryFile, String)| {
            let path = documents.join(&file.path);
            (path.display().to_string(), name.clone())
        };
        let mut files: Vec<_> = self.documents.iter().map(place).collect();
        files.extend(self.known.iter().cloned());
        files.sort();
        self.text(&files)
    }

    /// The same without the files to look things up in, for a session that has none of them.
    pub fn told_alone(&self) -> Option<String> {
        self.text(&[])
    }

    fn text(&self, files: &[(String, String)]) -> Option<String> {
        let mut text = String::new();
        for (file, said) in &self.told {
            text += &format!("\n\n# From `{file}`\n\n{}", said.trim());
        }
        if !files.is_empty() {
            text += &format!("\n\n{}", lookup_text(files).trim());
        }
        (!text.is_empty()).then(|| {
            format!(
                "The user keeps these instructions for this project in Lodestone. Follow them as you follow the CLAUDE.md of a \
                 project. Where a file of the project says the same in other words, these are the newer ones.{text}\n"
            )
        })
    }

    /// Writes it into an empty folder of Lodestone, and says what is where.
    pub fn write(&self, folder: &Path) -> std::result::Result<Given, FileError> {
        let mut given = Given::default();
        let documents = folder.join(DOCUMENTS);
        if let Some(text) = self.told(&documents) {
            let place = folder.join(TOLD_FILE);
            put(&place, &text)?;
            given.instructions = Some(place);
        }
        for (file, _) in &self.documents {
            write_file(&documents.join(&file.path), file)?;
            given.documents = Some(documents.clone());
        }
        if !self.has_plugin() {
            return Ok(given);
        }
        let about = json!({
            "name": PLUGIN,
            "description": "What the library has for this session.",
            "version": "1.0.0",
        });
        put(
            &folder.join(".claude-plugin/plugin.json"),
            &about.to_string(),
        )?;
        for file in &self.plugin {
            write_file(&folder.join(file.path.trim_start_matches(".claude/")), file)?;
        }
        if !self.hooks.is_empty() {
            let hooks = json!({ "hooks": self.hooks });
            put(&folder.join("hooks/hooks.json"), &hooks.to_string())?;
        }
        given.plugin = Some(folder.to_owned());
        Ok(given)
    }
}

impl ProjectLibrary<'_> {
    /// What a session gets that works in `folder`: a copy of the project, whose files Claude Code reads by itself.
    pub async fn for_session(&self, tags: &[String], folder: &Path) -> Result<SessionLibrary> {
        let state = self.state().await?;
        let project = &self.project.id;
        let look = look(folder, &state.items, &state.order, project, &state.known);
        let is_there = |path: &str| {
            let file = look.files.iter().find(|f| f.path == path);
            file.is_some_and(|f| f.reaches_a_session() && (path != AGENTS_FILE || is_read(folder)))
        };
        Ok(SessionLibrary::beside(
            &state.items,
            &state.order,
            project,
            tags,
            &is_there,
            &hooks_in(folder),
        ))
    }
}

/// Whether Claude Code reads `AGENTS.md` in this folder.
fn is_read(folder: &Path) -> bool {
    match read_file(folder, CLAUDE_FILE) {
        Ok(Some(claude)) => names_agents(&claude),
        _ => true,
    }
}

/// The hooks in the settings of the project's folder.
fn hooks_in(folder: &Path) -> Value {
    let text = read_file(folder, SETTINGS_FILE).ok().flatten();
    let values: Option<Value> = text.and_then(|t| serde_json::from_str(&t).ok());
    values.map(|mut v| v["hooks"].take()).unwrap_or_default()
}

/// The hooks that are not among the others.
fn without(hooks: &Value, others: &Value) -> Map<String, Value> {
    let mut left = Map::new();
    for (event, groups) in hooks.as_object().into_iter().flatten() {
        let there = others[event].as_array();
        let is_new = |g: &&Value| !there.is_some_and(|all| all.contains(g));
        let groups: Vec<Value> = groups
            .as_array()
            .into_iter()
            .flatten()
            .filter(is_new)
            .cloned()
            .collect();
        if !groups.is_empty() {
            left.insert(event.clone(), Value::Array(groups));
        }
    }
    left
}

/// Lets the commands start a script where it is for the session, not in the project.
fn move_script(hooks: &mut Map<String, Value>, script: &str) {
    let new = script.trim_start_matches(".claude/");
    let commands = hooks
        .values_mut()
        .filter_map(Value::as_array_mut)
        .flatten()
        .filter_map(|group| group["hooks"].as_array_mut())
        .flatten();
    for hook in commands {
        let Some(command) = hook["command"].as_str() else {
            continue;
        };
        let mut command = command.to_owned();
        for (before, after) in [
            ("\"$CLAUDE_PROJECT_DIR\"/", "\"${CLAUDE_PLUGIN_ROOT}\"/"),
            ("\"${CLAUDE_PROJECT_DIR}\"/", "\"${CLAUDE_PLUGIN_ROOT}\"/"),
            ("$CLAUDE_PROJECT_DIR/", "${CLAUDE_PLUGIN_ROOT}/"),
            ("${CLAUDE_PROJECT_DIR}/", "${CLAUDE_PLUGIN_ROOT}/"),
            ("./", "\"${CLAUDE_PLUGIN_ROOT}\"/"),
            ("", "\"${CLAUDE_PLUGIN_ROOT}\"/"),
        ] {
            command = command.replace(&format!("{before}{script}"), &format!("{after}{new}"));
        }
        hook["command"] = json!(command);
    }
}

fn write_file(place: &Path, file: &LibraryFile) -> std::result::Result<(), FileError> {
    let Content::Whole(text) = &file.content else {
        return Ok(());
    };
    put(place, text)?;
    if file.executable {
        make_executable(place)?;
    }
    Ok(())
}

fn put(path: &Path, text: &str) -> std::result::Result<(), FileError> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(at(folder))?;
    }
    lodestone_files::write(path, text)
}
