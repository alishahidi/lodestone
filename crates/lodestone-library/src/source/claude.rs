//! The files that Claude Code reads, as items: of a project, of a `.claude` folder, or of a plugin.

use lodestone_domain::{InstructionFile, ItemBody};

use super::names::{note_new_name, title};
use super::settings;
use super::tree::{below, Beside, Tree};
use super::{Found, Gathered};
use crate::form::plain;
use crate::front::Front;
use crate::look::{AGENTS_FILE, CLAUDE_FILE};
use crate::part::Parted;

/// The priority of a rule that nobody gave one.
const PRIORITY: u8 = 50;

/// Rules that Lodestone wrote from a whole library.
const OWN_RULES: [&str; 2] = ["lodestone-order", "lodestone-lookup"];

/// How deep folders with documents go.
const MAX_DEPTH: usize = 6;

/// Reads what a folder has. `name` is that of the source.
pub(super) fn read(tree: &mut Tree, name: &str) -> Gathered {
    let mut found = Gathered::default();
    let folder = tree.root().file_name().is_some_and(|n| n == ".claude");
    let has = |path: &str| {
        let (above, last) = path.rsplit_once('/').unwrap_or(("", path));
        let entries = tree.entries(above, &mut vec![]);
        entries.iter().any(|e| e.name == last && e.is_folder)
    };
    let is_plugin = has(".claude-plugin");
    let is_setup = folder || is_plugin;
    let has_claude = has(".claude");
    let base = if is_setup { "" } else { ".claude" };
    for (file, path) in [
        (InstructionFile::Claude, CLAUDE_FILE),
        (InstructionFile::Claude, ".claude/CLAUDE.md"),
        (InstructionFile::Agents, AGENTS_FILE),
    ] {
        instructions(tree, &mut found, name, file, path);
    }
    rules(tree, &mut found, &below(base, "rules"));
    agents(tree, &mut found, &below(base, "agents"));
    skills(tree, &mut found, &below(base, "skills"));
    commands(tree, &mut found, &below(base, "commands"));
    let hooks = match is_plugin {
        true => "hooks/hooks.json".to_owned(),
        false => below(base, "settings.json"),
    };
    settings::hooks(tree, &mut found, &hooks, &below(base, "hooks"));
    settings::servers(tree, &mut found, ".mcp.json");
    if !is_setup {
        documents(tree, &mut found);
        let folder = ".claude/templates";
        for (stem, place) in texts(tree, &mut found, folder, ".md") {
            let body = |text| ItemBody::Template { text };
            plain_text(tree, &mut found, title(&stem), place, body);
        }
        let folder = ".claude/requests";
        for (stem, place) in texts(tree, &mut found, folder, ".http") {
            let body = |text| ItemBody::Request { text };
            plain_text(tree, &mut found, title(&stem), place, body);
        }
    }
    if !is_setup && !has_claude {
        // A collection of skills.
        skills(tree, &mut found, "skills");
        skills(tree, &mut found, "");
        only_skill(tree, &mut found, name);
    }
    found
}

/// Reads a file, and notes why it was left out. `None` when there is nothing to read.
pub(super) fn text(tree: &mut Tree, found: &mut Gathered, path: &str) -> Option<String> {
    match tree.text(path) {
        Ok(text) => text,
        Err(why) => {
            found.notes.push(why);
            None
        }
    }
}

fn instructions(
    tree: &mut Tree,
    found: &mut Gathered,
    source: &str,
    file: InstructionFile,
    place: &str,
) {
    let Some(text) = text(tree, found, place) else {
        return;
    };
    // What Lodestone wrote there is in a library already.
    let own = match Parted::new(&text) {
        Ok(parted) => parted.own(),
        Err(_) => text,
    };
    // Lodestone writes this line itself when both files have a text.
    let lines = own.lines().filter(|l| l.trim() != "@AGENTS.md");
    let own = lines.collect::<Vec<_>>().join("\n");
    if own.trim().is_empty() {
        return;
    }
    let mut notes = Vec::new();
    let is_import = |word: &str| {
        let path = word.strip_prefix('@').unwrap_or_default();
        path.contains('/') || path.ends_with(".md")
    };
    if own.split_whitespace().any(is_import) {
        let why = "It names other files with @. They do not come along.";
        notes.push(why.to_owned());
    }
    found.items.push(Found {
        name: format!("{source}: {}", place),
        body: ItemBody::Instructions {
            file,
            text: said(&own),
        },
        place: place.to_owned(),
        notes,
    });
}

fn rules(tree: &mut Tree, found: &mut Gathered, folder: &str) {
    for (stem, place) in texts(tree, found, folder, ".md") {
        if OWN_RULES.contains(&stem.as_str()) {
            continue;
        }
        let Some(file) = text(tree, found, &place) else {
            continue;
        };
        let Some(front) = front(found, &file, &place) else {
            continue;
        };
        found.items.push(Found {
            name: title(&stem),
            body: ItemBody::Rule {
                paths: one_way(front.list_of("paths")),
                priority: PRIORITY,
                text: said(front.text),
            },
            notes: notes(&front, &["paths"]),
            place,
        });
    }
}

fn agents(tree: &mut Tree, found: &mut Gathered, folder: &str) {
    for (stem, place) in texts(tree, found, folder, ".md") {
        let Some(file) = text(tree, found, &place) else {
            continue;
        };
        let Some(front) = front(found, &file, &place) else {
            continue;
        };
        let name = front.text_of("name").filter(|n| !n.is_empty());
        let name = name.unwrap_or(stem);
        let mut notes = notes(&front, &["name", "description", "model", "tools"]);
        notes.extend(note_new_name(&name));
        let model = front.text_of("model").filter(|m| m != "inherit");
        found.items.push(Found {
            body: ItemBody::Agent {
                description: front.text_of("description").unwrap_or_default(),
                model,
                tools: front.list_of("tools"),
                text: said(front.text),
            },
            name,
            notes,
            place,
        });
    }
}

/// The skills in the folders of a folder.
fn skills(tree: &mut Tree, found: &mut Gathered, folder: &str) {
    let mut links = Vec::new();
    for entry in tree.entries(folder, &mut links) {
        let own = below(folder, &entry.name);
        let place = below(&own, "SKILL.md");
        if !entry.is_folder {
            continue;
        }
        if let Some(file) = text(tree, found, &place) {
            let beside = tree.beside(&own, "SKILL.md");
            skill(found, &entry.name, &place, &file, beside);
        }
    }
    // At the top of a repository links are ordinary, and none of them is a skill for sure.
    if !folder.is_empty() {
        found.notes.append(&mut links);
    }
}

/// A folder that is one skill.
fn only_skill(tree: &mut Tree, found: &mut Gathered, source: &str) {
    if let Some(file) = text(tree, found, "SKILL.md") {
        let beside = tree.beside("", "SKILL.md");
        let name = Front::read(&file).and_then(|f| f.text_of("name"));
        let name = name.filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| source.to_owned());
        skill(found, &name, "SKILL.md", &file, beside);
    }
}

/// Adds one skill.
pub(super) fn skill(found: &mut Gathered, name: &str, place: &str, file: &str, beside: Beside) {
    let Some(front) = front(found, file, place) else {
        return;
    };
    let mut notes = notes(&front, &["name", "description", "tags"]);
    notes.extend(note_new_name(name));
    notes.extend(beside.notes);
    let text = said(front.text);
    let description = front.text_of("description").filter(|d| !d.is_empty());
    // Claude Code takes the first lines too.
    let first = || text.split("\n\n").find(|part| !part.starts_with('#'));
    let description = description.or_else(|| Some(first()?.replace('\n', " ")));
    found.items.push(Found {
        name: name.to_owned(),
        body: ItemBody::Skill {
            description: description.unwrap_or_default(),
            tags: front.list_of("tags"),
            text,
            files: beside.files,
        },
        place: place.to_owned(),
        notes,
    });
}

fn commands(tree: &mut Tree, found: &mut Gathered, folder: &str) {
    for (stem, place) in texts(tree, found, folder, ".md") {
        let Some(file) = text(tree, found, &place) else {
            continue;
        };
        let Some(front) = front(found, &file, &place) else {
            continue;
        };
        let mut notes = notes(&front, &["description", "argument-hint"]);
        notes.extend(note_new_name(&stem));
        found.items.push(Found {
            name: stem,
            body: ItemBody::Command {
                description: front.text_of("description").unwrap_or_default(),
                argument_hint: argument_hint(&file, &front),
                text: said(front.text),
            },
            notes,
            place,
        });
    }
}

/// `[module]` looks like a list, and is meant as it is written.
fn argument_hint(file: &str, front: &Front<'_>) -> String {
    let written = file
        .lines()
        .find_map(|l| l.strip_prefix("argument-hint:"))
        .map(str::trim)
        .filter(|value| value.starts_with('['));
    let hint = written.map(str::to_owned);
    hint.or_else(|| front.text_of("argument-hint"))
        .unwrap_or_default()
}

fn documents(tree: &mut Tree, found: &mut Gathered) {
    let mut places = texts(tree, found, "docs", ".md");
    places.extend(texts(tree, found, "docs", ".txt"));
    for (stem, place) in places {
        let path = place.clone();
        let body = |text| ItemBody::Context { path, text };
        plain_text(tree, found, title(&stem.to_lowercase()), place, body);
    }
}

/// Adds an item that is nothing but a text.
fn plain_text(
    tree: &mut Tree,
    found: &mut Gathered,
    name: String,
    place: String,
    body: impl FnOnce(String) -> ItemBody,
) {
    if let Some(file) = text(tree, found, &place) {
        found.items.push(Found {
            name,
            body: body(said(&file)),
            place,
            notes: vec![],
        });
    }
}

/// The files with this ending below a folder: a name for each, and its place. `git/push.md` is `git-push`.
fn texts(
    tree: &mut Tree,
    found: &mut Gathered,
    folder: &str,
    ending: &str,
) -> Vec<(String, String)> {
    let mut texts = Vec::new();
    let mut folders = vec![(String::new(), 0)];
    while let Some((inside, depth)) = folders.pop() {
        for entry in tree.entries(&below(folder, &inside), &mut found.notes) {
            let name = below(&inside, &entry.name);
            if entry.is_folder {
                if depth < MAX_DEPTH && !entry.name.starts_with('.') {
                    folders.push((name, depth + 1));
                }
            } else if let Some(stem) = name.strip_suffix(ending) {
                texts.push((stem.replace('/', "-"), below(folder, &name)));
            }
        }
    }
    texts.sort();
    texts
}

/// Splits a file, or notes that Claude Code would not read it either.
fn front<'a>(found: &mut Gathered, file: &'a str, place: &str) -> Option<Front<'a>> {
    let front = Front::read(file);
    if front.is_none() {
        found.notes.push(format!(
            "{place} was left out: the fields at its top cannot be read."
        ));
    }
    front
}

/// Names the fields that the library does not have.
fn notes(front: &Front<'_>, known: &[&str]) -> Vec<String> {
    let others = front.others(known);
    match others.is_empty() {
        true => vec![],
        false => vec![format!(
            "The library does not have these fields, so they are left out: {}.",
            others.join(", ")
        )],
    }
}

/// A text without empty lines around it.
fn said(text: &str) -> String {
    plain(text).trim_matches('\n').to_owned()
}

/// Lodestone writes `[id]` twice, because it can be the name of a folder or a set of letters. Once is
/// enough for the library.
fn one_way(paths: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for path in paths {
        let plain = path.replace("\\[", "[").replace("\\]", "]");
        if plain == path || !kept.contains(&plain) {
            kept.push(path);
        }
    }
    kept
}
