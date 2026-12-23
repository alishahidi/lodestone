//! What an item must be like, so that Claude Code reads it. It skips most mistakes without a word
//! (decision D57), so they are found here.

use std::collections::BTreeMap;

use super::files::check_files;
use super::{ItemBody, LibraryKind, McpServer};
use crate::scope::{is_reserved, Scope};

/// The highest priority of a rule.
pub const MAX_PRIORITY: u8 = 100;

/// The longest text of an item, in bytes. Claude Code would cut a longer one.
pub const MAX_TEXT: usize = 200_000;

/// The longest name of a file, in characters. A file system allows 255 bytes, and one character can
/// have four.
const MAX_SLUG: usize = 60;

/// Longest description, in characters, as skills have it: Claude Code gives all of them to every session.
const MAX_DESCRIPTION: usize = 1_024;

/// Longest time a hook may take, in seconds.
const MAX_TIMEOUT: u32 = 3_600;

/// Most tags of a skill, and the longest one in characters.
const MAX_TAGS: usize = 20;
const MAX_TAG: usize = 40;

/// Names that Windows keeps for itself, with any ending.
const WINDOWS_NAMES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Rules that Lodestone writes itself begin like this.
const OWN: &str = "lodestone-";

/// The name of an item's file: small letters, digits, `-` and `_`.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() || c == '_' {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.chars().take(MAX_SLUG).collect();
    slug.trim_end_matches('-').to_owned()
}

/// Whether two items, each by its kind and name, would be one file. A skill hides a command: Claude Code
/// calls both by one name.
pub fn same_file(one: (LibraryKind, &str), other: (LibraryKind, &str)) -> bool {
    let kind = |kind| match kind {
        LibraryKind::Command => LibraryKind::Skill,
        other => other,
    };
    kind(one.0) == kind(other.0) && slug(one.1) == slug(other.1)
}

/// Whether Windows cannot have a file of this name, without its ending.
pub(super) fn is_windows_name(name: &str) -> bool {
    let name = name.to_lowercase();
    let numbered = |start: &str| {
        let rest = name.strip_prefix(start);
        rest.is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit())
    };
    WINDOWS_NAMES.contains(&name.as_str()) || numbered("com") || numbered("lpt")
}

/// A tag as it is compared: `#UI ` and `ui` are the same.
pub fn tag(text: &str) -> String {
    text.trim().trim_start_matches('#').trim().to_lowercase()
}

/// The name of an item's file, or why the item cannot have this name.
pub(super) fn file_name(kind: LibraryKind, name: &str) -> Result<String, String> {
    // It is also shown to the agents, in a list with one line for each.
    if name.contains(char::is_control) {
        return Err("The name must be one line.".into());
    }
    let slug = slug(name);
    if slug.is_empty() {
        return Err("The name needs a letter or a digit.".into());
    }
    if is_windows_name(&slug) || (kind == LibraryKind::Rule && slug.starts_with(OWN)) {
        return Err(format!(
            "\"{name}\" cannot be the name of a file. Choose another name."
        ));
    }
    Ok(slug)
}

impl ItemBody {
    /// The name of the item's file, or why it cannot have this name.
    pub fn slug_for(&self, name: &str) -> Result<String, String> {
        file_name(self.kind(), name)
    }

    /// The body as it is kept: without spaces around its values, and with paths that Claude Code
    /// understands. Or what is wrong with it, for the user.
    pub fn checked(mut self) -> Result<Self, String> {
        match &mut self {
            Self::Rule {
                paths,
                priority,
                text,
            } => {
                if *priority > MAX_PRIORITY {
                    return Err(format!("A priority is at most {MAX_PRIORITY}."));
                }
                *paths = paths.iter().map(|p| glob(p)).collect::<Result<_, _>>()?;
                needed("The rule", text)?;
            }
            Self::Instructions { text, .. } | Self::Template { text } | Self::Request { text } => {
                needed("The text", text)?
            }
            Self::Agent {
                description,
                model,
                tools,
                text,
            } => {
                described(description)?;
                *model = model.take().and_then(|m| some(&m));
                let is_model = |c: char| c.is_ascii_alphanumeric() || "-._:/[]@".contains(c);
                if model.iter().any(|m| !m.chars().all(is_model)) {
                    return Err("That is not the name of a model.".into());
                }
                *tools = tools.iter().filter_map(|t| some(t)).collect();
                if tools.iter().any(|t| t.contains(char::is_control)) {
                    return Err("The name of a tool is one line.".into());
                }
                needed("The prompt", text)?;
            }
            Self::Skill {
                description,
                tags,
                text,
                files,
            } => {
                described(description)?;
                *tags = checked_tags(tags)?;
                needed("The text", text)?;
                check_files(files)?;
                if files
                    .iter()
                    .any(|f| f.path.eq_ignore_ascii_case("SKILL.md"))
                {
                    return Err("SKILL.md is the text of the skill, not a file beside it.".into());
                }
            }
            Self::Hook {
                event,
                matcher,
                command,
                timeout_secs,
                status_message,
                known_failures,
                files,
            } => {
                for value in [&mut *event, &mut *matcher, &mut *status_message] {
                    one_line(value)?;
                }
                if event.is_empty() || !event.chars().all(|c| c.is_ascii_alphabetic()) {
                    return Err("Choose when the hook runs.".into());
                }
                needed("The command", command)?;
                if timeout_secs.is_some_and(|s| !(1..=MAX_TIMEOUT).contains(&s)) {
                    return Err("A hook can take from 1 second to 1 hour.".into());
                }
                if !known_failures.trim().is_empty() {
                    needed("The list", known_failures)?;
                }
                check_files(files)?;
            }
            Self::Command {
                description,
                argument_hint,
                text,
            } => {
                short(description)?;
                one_line(argument_hint)?;
                needed("The prompt", text)?;
            }
            Self::McpServer { server } => check_server(server)?,
            Self::Context { path, text } => {
                *path = document_path(path)?;
                needed("The document", text)?;
            }
        }
        Ok(self)
    }
}

fn some(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A text that must say something.
fn needed(what: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{what} is empty."));
    }
    if text.len() > MAX_TEXT {
        let kilobytes = MAX_TEXT / 1_000;
        return Err(format!("{what} is longer than {kilobytes} kB."));
    }
    if text.contains('\0') {
        return Err(format!("{what} is not a text."));
    }
    Ok(())
}

fn short(description: &mut String) -> Result<(), String> {
    *description = description.trim().to_owned();
    if description.contains('\0') || description.chars().count() > MAX_DESCRIPTION {
        return Err(format!(
            "A description has at most {MAX_DESCRIPTION} characters."
        ));
    }
    Ok(())
}

fn described(description: &mut String) -> Result<(), String> {
    short(description)?;
    if description.is_empty() {
        return Err("Say when to use it: Claude Code decides by the description.".into());
    }
    Ok(())
}

fn one_line(value: &mut String) -> Result<(), String> {
    *value = value.trim().to_owned();
    if value.contains(char::is_control) {
        return Err("This must be one line.".into());
    }
    Ok(())
}

fn checked_tags(tags: &[String]) -> Result<Vec<String>, String> {
    let mut checked: Vec<String> = Vec::new();
    for tag in tags.iter().map(|t| tag(t)).filter(|t| !t.is_empty()) {
        if tag.chars().count() > MAX_TAG || tag.contains(|c: char| c.is_control() || c == ',') {
            return Err(format!(
                "\"{tag}\" cannot be a tag. Use a short word, such as db."
            ));
        }
        if !checked.contains(&tag) {
            checked.push(tag);
        }
    }
    if checked.len() > MAX_TAGS {
        return Err(format!("A skill has at most {MAX_TAGS} tags."));
    }
    Ok(checked)
}

/// One path of a rule. `./src` would never match in Claude Code, and `!src` does not take a folder
/// out again.
fn glob(path: &str) -> Result<String, String> {
    let mut path = path.trim();
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    let wrong = |why: &str| Err(format!("\"{path}\" cannot be a path of a rule: {why}."));
    if path.is_empty() {
        return Err("A path is empty.".into());
    }
    if path.starts_with('!') {
        return wrong("Claude Code cannot leave files out");
    }
    if path.contains(char::is_control) {
        return wrong("it is not one line");
    }
    if path.starts_with('~') || path.split('/').any(|part| part == "..") {
        return wrong("it leads out of the project");
    }
    if has_loose_comma(path) {
        return wrong("write each path on its own");
    }
    Scope::new(&[path.to_owned()]).map_err(|e| e.to_string())?;
    Ok(path.to_owned())
}

/// Whether a comma stands outside of `{a,b}`.
fn has_loose_comma(path: &str) -> bool {
    let mut depth = 0_i32;
    path.chars().any(|c| {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        c == ',' && depth <= 0
    })
}

/// The file of a document. It must be safe to write, and must not be one that another kind writes.
fn document_path(path: &str) -> Result<String, String> {
    let path = path.trim().trim_start_matches("./");
    let wrong = |why: &str| {
        Err(format!(
            "\"{path}\" cannot be the file of a document: {why}."
        ))
    };
    if path.is_empty() || path.ends_with('/') {
        return Err("A document needs a file, such as docs/project-map.md.".into());
    }
    if path.starts_with(['/', '~']) || path.contains(['\\', ':']) {
        return wrong("write it from the project's folder, with /");
    }
    if path.contains(|c: char| c.is_control() || "*?\"<>|".contains(c)) {
        return wrong("it has a character that is not allowed");
    }
    let mut parts = path.split('/');
    if parts.any(|part| part.is_empty() || part == "." || part == "..") {
        return wrong("it leads out of the project");
    }
    let begins = path.split('/').next().unwrap_or_default().to_lowercase();
    if is_reserved(path) || begins == ".claude" {
        return wrong("that folder belongs to a program");
    }
    let is_text = [".md", ".txt"]
        .iter()
        .any(|end| path.to_lowercase().ends_with(end));
    if !is_text {
        return wrong("a document ends with .md or .txt");
    }
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    if ["claude.md", "claude.local.md", "agents.md"].contains(&name.as_str()) {
        return wrong("use the instructions for that");
    }
    Ok(path.to_owned())
}

fn check_server(server: &mut McpServer) -> Result<(), String> {
    match server {
        McpServer::Stdio { command, args, env } => {
            one_line(command)?;
            if command.is_empty() {
                return Err("The server needs a command.".into());
            }
            if args.iter().any(|arg| arg.contains('\0')) {
                return Err("This is not a text.".into());
            }
            *env = named(env)?;
        }
        McpServer::Http { url, headers } | McpServer::Sse { url, headers } => {
            one_line(url)?;
            // An address may come from the environment as a whole.
            let is_address = ["https://", "http://", "${"]
                .iter()
                .any(|s| url.starts_with(s));
            if !is_address || url.contains(char::is_whitespace) {
                return Err("The address begins with https:// or http://.".into());
            }
            *headers = named(headers)?;
        }
    }
    Ok(())
}

/// Values with names that a program or a request can have.
fn named(values: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut checked = BTreeMap::new();
    for (name, value) in values {
        let (name, mut value) = (name.trim(), value.clone());
        if name.is_empty() || !name.chars().all(is_name) {
            return Err(format!("\"{name}\" cannot be the name of a value."));
        }
        one_line(&mut value)?;
        checked.insert(name.to_owned(), value);
    }
    Ok(checked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::InstructionFile;

    fn rule(paths: &[&str]) -> ItemBody {
        ItemBody::Rule {
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
            priority: 40,
            text: "Use records for DTOs.".into(),
        }
    }

    fn context(path: &str) -> ItemBody {
        ItemBody::Context {
            path: path.into(),
            text: "Who owns what.".into(),
        }
    }

    fn hook(event: &str, timeout_secs: Option<u32>) -> ItemBody {
        ItemBody::Hook {
            event: event.into(),
            matcher: String::new(),
            command: "make test".into(),
            timeout_secs,
            status_message: " Testing ".into(),
            known_failures: String::new(),
            files: vec![],
        }
    }

    #[test]
    fn the_tags_of_a_skill_are_compared_in_one_form() {
        let skill = |tags: &[&str]| ItemBody::Skill {
            description: "For screens".into(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            text: "Look.".into(),
            files: vec![],
        };
        let body = skill(&["#UI ", "ui", "", "db"]).checked().unwrap();
        assert_eq!(body.tags(), ["ui", "db"]);
        assert!(skill(&["ui, db"]).checked().is_err());
        let many: Vec<String> = (0..21).map(|n| format!("t{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(skill(&many).checked().is_err());
    }

    #[test]
    fn a_name_becomes_the_name_of_a_file() {
        let long = "ü".repeat(200);
        for (name, expected) in [
            ("Java style", "java-style"),
            ("/verify", "verify"),
            ("  Money & rounding!  ", "money-rounding"),
            ("../../etc/passwd", "etc-passwd"),
            ("my_server", "my_server"),
            ("قوانین پول", "قوانین-پول"),
            ("!?", ""),
            (long.as_str(), &long[..MAX_SLUG * 2]),
        ] {
            assert_eq!(slug(name), expected);
        }
    }

    #[test]
    fn names_that_cannot_be_files_are_refused() {
        for name in [
            "",
            " / ",
            "a\nb",
            "Con",
            "nul",
            "COM1",
            "lpt9",
            "Lodestone order",
        ] {
            assert!(rule(&[]).slug_for(name).is_err(), "{name}");
        }
        for name in ["Console", "com10", "com0", "Lodestone"] {
            assert!(rule(&[]).slug_for(name).is_ok(), "{name}");
        }
        assert!(context("a.md").slug_for("Lodestone order").is_ok());
    }

    #[test]
    fn paths_are_cleaned_up_or_refused() {
        let ItemBody::Rule { paths, .. } = rule(&[" ./src/**/*.{java,kt} ", "/web", "app/[id]/**"])
            .checked()
            .unwrap()
        else {
            panic!("not a rule");
        };
        assert_eq!(paths, ["src/**/*.{java,kt}", "/web", "app/[id]/**"]);
        for (path, why) in [
            ("", "empty"),
            ("./", "empty"),
            ("!src/gen/**", "leave files out"),
            ("../other/**", "out of the project"),
            ("~/x", "out of the project"),
            ("web/**, src/**", "on its own"),
            ("src/{a,b", "has no"),
            ("a\nb", "one line"),
        ] {
            let error = rule(&[path]).checked().unwrap_err();
            assert!(error.contains(why), "{path:?}: {error}");
        }
    }

    #[test]
    fn a_document_stays_in_its_place() {
        let kept = context(" ./docs/project-map.md ").checked().unwrap();
        assert_eq!(kept, context("docs/project-map.md"));
        for path in [
            "",
            "docs/",
            "/etc/a.md",
            "C:/a.md",
            "docs\\a.md",
            "docs/../../a.md",
            "docs//a.md",
            ".git/a.md",
            ".lodestone/a.md",
            ".claude/rules/a.md",
            ".Claude/rules/a.md",
            "src/main.rs",
            "docs/*.md",
            "CLAUDE.md",
            "src/agents.md",
        ] {
            assert!(context(path).checked().is_err(), "{path}");
        }
    }

    #[test]
    fn what_claude_code_would_skip_is_refused() {
        let agent = |description: &str, model: &str, text: &str| ItemBody::Agent {
            description: description.into(),
            model: Some(model.into()),
            tools: vec![" Read ".into(), String::new()],
            text: text.into(),
        };
        let ItemBody::Agent { model, tools, .. } = agent("Plans", " ", "Plan.").checked().unwrap()
        else {
            panic!("not an agent");
        };
        assert_eq!((model, tools), (None, vec!["Read".to_owned()]));
        for broken in [
            agent(" ", "opus", "Plan."),
            agent("Plans", "opus\nname: x", "Plan."),
            agent("Plans", "opus", " \n"),
            hook("", None),
            hook("after stop", None),
            hook("Stop", Some(0)),
            hook("Stop", Some(MAX_TIMEOUT + 1)),
            ItemBody::Instructions {
                file: InstructionFile::Claude,
                text: "x".repeat(MAX_TEXT + 1),
            },
        ] {
            assert!(broken.clone().checked().is_err(), "{broken:?}");
        }
        let ItemBody::Hook { status_message, .. } = hook("Stop", Some(120)).checked().unwrap()
        else {
            panic!("not a hook");
        };
        assert_eq!(status_message, "Testing");
    }

    #[test]
    fn a_server_needs_a_command_or_an_address() {
        let http = |url: &str, name: &str| ItemBody::McpServer {
            server: McpServer::Http {
                url: url.into(),
                headers: BTreeMap::from([(name.to_owned(), "${TOKEN}".to_owned())]),
            },
        };
        assert!(http("https://mcp.acme.test/x", "X-Key").checked().is_ok());
        assert!(http("${MCP_URL:-http://localhost}", "X-Key")
            .checked()
            .is_ok());
        assert!(http("ftp://acme.test", "X-Key").checked().is_err());
        assert!(http("https://acme.test/a b", "X-Key").checked().is_err());
        assert!(http("https://acme.test", "X Key").checked().is_err());
        let none = McpServer::Stdio {
            command: " ".into(),
            args: vec![],
            env: BTreeMap::new(),
        };
        assert!(ItemBody::McpServer { server: none }.checked().is_err());
    }
}
