//! The library: everything that guides the agents of a workspace, before it becomes files.

mod check;
mod files;
mod order;
mod paths;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use check::{same_file, slug, tag, MAX_PRIORITY, MAX_TEXT};
pub use files::MAX_FILES;
pub use order::{default_order, is_whole_order, InstructionSource};
pub use paths::{covers_in, rule_covers, PathRule};

use crate::enums::ParseEnumError;

string_enum! {
    /// What an item of the library is.
    pub enum LibraryKind {
        /// What the agents must or must not do, for all files or for some.
        Rule => "rule",
        /// Text for `CLAUDE.md` or `AGENTS.md`.
        Instructions => "instructions",
        /// An agent that a session can hand work to.
        Agent => "agent",
        /// Knowledge that a session loads when it needs it.
        Skill => "skill",
        /// A program that runs when something happens in a session.
        Hook => "hook",
        /// A prompt with a name, such as `/verify`.
        Command => "command",
        /// A program or an address that gives a session more tools.
        McpServer => "mcp_server",
        /// A document to look things up in.
        Context => "context",
        /// The form of a text, such as a pull request.
        Template => "template",
        /// Requests to an API, without secrets.
        Request => "request",
    }
}

string_enum! {
    /// A file with the main instructions of a project.
    pub enum InstructionFile {
        /// `CLAUDE.md`, which Claude Code reads first.
        Claude => "CLAUDE.md",
        /// `AGENTS.md`, which other tools read too.
        Agents => "AGENTS.md",
    }
}

string_enum! {
    /// What kind of place items of the library came from.
    pub enum SourceKind {
        /// Lodestone itself.
        BuiltIn => "built_in",
        /// A folder on this computer.
        Folder => "folder",
        /// A git repository, by its address.
        Git => "git",
    }
}

/// How a session reaches an MCP server. Secrets stand in it only as `${NAME}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpServer {
    /// A program on this computer.
    Stdio {
        /// The program.
        command: String,
        /// What it is started with.
        args: Vec<String>,
        /// Its environment.
        env: BTreeMap<String, String>,
    },
    /// An address.
    Http {
        /// The address.
        url: String,
        /// Headers of each request.
        headers: BTreeMap<String, String>,
    },
    /// An address that speaks the older protocol.
    Sse {
        /// The address.
        url: String,
        /// Headers of each request.
        headers: BTreeMap<String, String>,
    },
}

/// A file that belongs to an item, such as a script of a skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ItemFile {
    /// Its path from the folder of the skill, or from the folder of all hooks.
    pub path: String,
    /// What it says.
    pub text: String,
    /// Whether it can be started as a program.
    #[serde(default)]
    pub executable: bool,
}

/// What an item says, by its kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemBody {
    /// See [`LibraryKind::Rule`].
    Rule {
        /// The files it is for, as in a `.gitignore`. None means every file.
        paths: Vec<String>,
        /// From 0 to [`MAX_PRIORITY`]. The higher one wins when two rules of one sort disagree.
        priority: u8,
        /// The rule.
        text: String,
    },
    /// See [`LibraryKind::Instructions`].
    Instructions {
        /// Where the text goes.
        file: InstructionFile,
        /// The text.
        text: String,
    },
    /// See [`LibraryKind::Agent`].
    Agent {
        /// When to use it. Claude Code decides by this.
        description: String,
        /// Its model. Without one Claude Code chooses.
        model: Option<String>,
        /// The only tools it has. None means all of them.
        tools: Vec<String>,
        /// Its prompt.
        text: String,
    },
    /// See [`LibraryKind::Skill`].
    Skill {
        /// When to use it. Claude Code decides by this.
        description: String,
        /// The tasks it is for. A task with one of these tags gets it. Without any, it is written into the
        /// project like the other items.
        #[serde(default)]
        tags: Vec<String>,
        /// What `SKILL.md` says.
        text: String,
        /// The files beside `SKILL.md`.
        #[serde(default)]
        files: Vec<ItemFile>,
    },
    /// See [`LibraryKind::Hook`].
    Hook {
        /// When it runs, by Claude Code's own name, such as `Stop`.
        event: String,
        /// Which tools it is for, such as `Edit|Write`. Empty means all.
        matcher: String,
        /// The command line.
        command: String,
        /// Seconds until it is stopped. Without a number Claude Code decides.
        timeout_secs: Option<u32>,
        /// What the user sees while it runs.
        status_message: String,
        /// A list for the command, such as tests that are known to fail. It becomes a file next to the
        /// settings.
        #[serde(default)]
        known_failures: String,
        /// Its scripts. They stand in `.claude/hooks`, and hooks can share one.
        #[serde(default)]
        files: Vec<ItemFile>,
    },
    /// See [`LibraryKind::Command`].
    Command {
        /// What it does.
        description: String,
        /// What can be written after its name.
        argument_hint: String,
        /// The prompt.
        text: String,
    },
    /// See [`LibraryKind::McpServer`].
    McpServer {
        /// How it is reached.
        server: McpServer,
    },
    /// See [`LibraryKind::Context`].
    Context {
        /// The file it becomes, from the project's folder.
        path: String,
        /// The document.
        text: String,
    },
    /// See [`LibraryKind::Template`].
    Template {
        /// The template.
        text: String,
    },
    /// See [`LibraryKind::Request`].
    Request {
        /// The requests, in the form of an `.http` file.
        text: String,
    },
}

impl ItemBody {
    /// What the item is.
    pub fn kind(&self) -> LibraryKind {
        match self {
            Self::Rule { .. } => LibraryKind::Rule,
            Self::Instructions { .. } => LibraryKind::Instructions,
            Self::Agent { .. } => LibraryKind::Agent,
            Self::Skill { .. } => LibraryKind::Skill,
            Self::Hook { .. } => LibraryKind::Hook,
            Self::Command { .. } => LibraryKind::Command,
            Self::McpServer { .. } => LibraryKind::McpServer,
            Self::Context { .. } => LibraryKind::Context,
            Self::Template { .. } => LibraryKind::Template,
            Self::Request { .. } => LibraryKind::Request,
        }
    }

    /// Whether a session starts a program on this computer because of it.
    pub fn starts_program(&self) -> bool {
        match self {
            Self::Hook { .. } => true,
            Self::McpServer { server } => matches!(server, McpServer::Stdio { .. }),
            // Claude Code runs these lines in a shell before the model reads the text.
            Self::Command { text, .. } | Self::Skill { text, .. } => {
                text.contains("!`") || text.contains("```!")
            }
            _ => false,
        }
    }

    /// The text that agents read. A hook and a server have none.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Rule { text, .. }
            | Self::Instructions { text, .. }
            | Self::Agent { text, .. }
            | Self::Skill { text, .. }
            | Self::Command { text, .. }
            | Self::Context { text, .. }
            | Self::Template { text }
            | Self::Request { text } => Some(text),
            Self::Hook { .. } | Self::McpServer { .. } => None,
        }
    }

    /// The same with another text. A hook and a server stay as they are.
    pub fn with_text(mut self, new: &str) -> Self {
        match &mut self {
            Self::Rule { text, .. }
            | Self::Instructions { text, .. }
            | Self::Agent { text, .. }
            | Self::Skill { text, .. }
            | Self::Command { text, .. }
            | Self::Context { text, .. }
            | Self::Template { text }
            | Self::Request { text } => *text = new.to_owned(),
            Self::Hook { .. } | Self::McpServer { .. } => {}
        }
        self
    }

    /// The files that belong to it.
    pub fn files(&self) -> &[ItemFile] {
        match self {
            Self::Skill { files, .. } | Self::Hook { files, .. } => files,
            _ => &[],
        }
    }

    /// The same with another text in the file at `path`.
    pub fn with_file(mut self, path: &str, new: &str) -> Self {
        if let Self::Skill { files, .. } | Self::Hook { files, .. } = &mut self {
            for file in files.iter_mut().filter(|f| f.path == path) {
                file.text = new.to_owned();
            }
        }
        self
    }

    /// The tags of the tasks it is for. Only skills have some.
    pub fn tags(&self) -> &[String] {
        match self {
            Self::Skill { tags, .. } => tags,
            _ => &[],
        }
    }
}

/// One item of a workspace's library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LibraryItem {
    /// ULID.
    pub id: String,
    /// The workspace whose library it is in.
    pub workspace_id: String,
    /// The only project it is for. `None` for an item of the workspace.
    pub project_id: Option<String>,
    /// The item of the workspace that it replaces in its project.
    pub overrides_id: Option<String>,
    /// The [`LibrarySource`] it came from. `None` for one that somebody wrote here.
    pub source_id: Option<String>,
    /// Name.
    pub name: String,
    /// Whether it is used at all.
    pub enabled: bool,
    /// The projects that use it. `None` means every one, also those that come later.
    pub used_by: Option<Vec<String>>,
    /// What it says.
    pub body: ItemBody,
    /// Counts up each time its name or body changes.
    pub version: i64,
    /// Creation time (Unix ms).
    pub created_at: i64,
    /// Last change (Unix ms).
    pub updated_at: i64,
}

/// A place that items of a workspace's library came from. Looking there again finds what is new.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LibrarySource {
    /// ULID.
    pub id: String,
    /// The workspace whose library it is for.
    pub workspace_id: String,
    /// What kind of place it is.
    pub kind: SourceKind,
    /// The folder or the git address. Empty for what comes with Lodestone.
    pub address: String,
    /// Its name.
    pub name: String,
    /// The commit it was read from the last time.
    pub revision: Option<String>,
    /// When something was taken from it first (Unix ms).
    pub created_at: i64,
    /// When something was taken from it last (Unix ms).
    pub updated_at: i64,
}

/// The items that count in a project: its own, and those of the workspace that it uses and does not
/// replace. An item that is replaced by one that is off is off.
pub fn in_project<'a>(items: &'a [LibraryItem], project_id: &str) -> Vec<&'a LibraryItem> {
    let own = |i: &&LibraryItem| i.project_id.as_deref() == Some(project_id);
    let replaced: Vec<&str> = items
        .iter()
        .filter(own)
        .filter_map(|i| i.overrides_id.as_deref())
        .collect();
    let counts = |i: &&LibraryItem| match &i.project_id {
        Some(owner) => owner == project_id,
        None => {
            let uses = |ids: &Vec<String>| ids.iter().any(|id| id == project_id);
            i.used_by.as_ref().is_none_or(uses) && !replaced.contains(&i.id.as_str())
        }
    };
    items.iter().filter(|i| i.enabled).filter(counts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str) -> LibraryItem {
        LibraryItem {
            id: id.into(),
            workspace_id: "w".into(),
            project_id: None,
            overrides_id: None,
            source_id: None,
            name: id.into(),
            enabled: true,
            used_by: None,
            body: ItemBody::Rule {
                paths: vec![],
                priority: 50,
                text: "Be kind.".into(),
            },
            version: 1,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn a_project_gets_its_own_items_and_those_it_uses() {
        let mut items = vec![rule("all"), rule("some"), rule("off"), rule("own")];
        items[1].used_by = Some(vec!["api".into()]);
        items[2].enabled = false;
        items[3].project_id = Some("web".into());
        let names = |project: &str| {
            let found = in_project(&items, project);
            found.iter().map(|i| i.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names("api"), ["all", "some"]);
        assert_eq!(names("web"), ["all", "own"]);
        assert_eq!(names("docs"), ["all"]);
    }

    #[test]
    fn an_override_replaces_the_item_in_its_project_only() {
        let mut items = vec![rule("style"), rule("changed")];
        items[1].project_id = Some("api".into());
        items[1].overrides_id = Some("style".into());
        let ids = |items: &[LibraryItem], project: &str| {
            let found = in_project(items, project);
            found.iter().map(|i| i.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(ids(&items, "api"), ["changed"]);
        assert_eq!(ids(&items, "web"), ["style"]);
        // Switched off for one project.
        items[1].enabled = false;
        assert!(ids(&items, "api").is_empty());
        // The project has a version of its own, so it does not matter that the original is off.
        items[1].enabled = true;
        items[0].enabled = false;
        assert_eq!(ids(&items, "api"), ["changed"]);
    }

    #[test]
    fn a_body_says_its_kind_in_json() {
        let body = ItemBody::McpServer {
            server: McpServer::Http {
                url: "https://mcp.acme.test".into(),
                headers: BTreeMap::new(),
            },
        };
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["kind"], body.kind().as_str());
        assert_eq!(json["server"]["type"], "http");
        assert_eq!(serde_json::from_value::<ItemBody>(json).unwrap(), body);
    }
}
