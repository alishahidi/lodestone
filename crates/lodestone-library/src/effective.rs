//! What a session that works on one file is told, and where each text is from.

use std::path::Path;

use lodestone_domain::library::{covers_in, rule_covers};
use lodestone_domain::{InstructionSource, ItemBody, LibraryItem};
use serde::Serialize;

use crate::apply::{LibraryError, ProjectLibrary, Result};
use crate::files::{Content, LOOKUP_FILE, ORDER_FILE};
use crate::form::split_rule;
use crate::look::{
    names_agents, read_file, FileLook, AGENTS_FILE, CLAUDE_FILE, CLAUDE_IN_FOLDER, CLAUDE_LOCAL,
};
use crate::merge::FileState;
use crate::part::Parted;

/// Where the rules of a project stand.
const RULES: &str = ".claude/rules";
/// More files than this are no rules that somebody wrote.
const MOST_RULES: usize = 500;

/// Whose text it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum InstructionFrom {
    /// A rule of the library for every file.
    WholeRule,
    /// A rule of the library for certain paths.
    ScopedRule,
    /// Instructions of the library for `CLAUDE.md` or `AGENTS.md`.
    Instructions,
    /// A file of the project.
    Project,
    /// What Lodestone writes itself: the order, and where to look things up.
    Lodestone,
}

/// One text that a session is given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Instruction {
    /// Whose text it is.
    pub from: InstructionFrom,
    /// The name of the item, or the file.
    pub name: String,
    /// The item of the library.
    pub item_id: Option<String>,
    /// The file it stands in.
    pub path: String,
    /// The priority of a rule of the library.
    pub priority: Option<u8>,
    /// The text without its fields.
    pub text: String,
    /// Whether somebody changed it by hand, so that the library says something else.
    pub by_hand: bool,
}

impl ProjectLibrary<'_> {
    /// What a session that works on `path` is told when the library is applied, the strongest first. What
    /// somebody changed by hand is taken as it is.
    pub async fn instructions_for(&self, path: &str) -> Result<Vec<Instruction>> {
        let root = Path::new(&self.project.root_path);
        let path = &inside(root, path)?;
        let (state, look) = {
            let _guard = crate::apply::ONE_AT_A_TIME.lock().await;
            self.look_now().await?
        };
        let mut found: Vec<(InstructionSource, Instruction)> = Vec::new();
        let folder = root.file_name().unwrap_or_default().to_string_lossy();
        for file in &look.files {
            found.extend(from_library(file, &state.items, &folder, path));
        }
        for file in own_files(root, path) {
            let looked = look.files.iter().find(|f| f.path == file);
            found.extend(from_project(root, &file, looked, path));
        }
        if !agents_are_read(root, &look.files) {
            // The library's own text reaches a session all the same.
            let is_own = |i: &Instruction| i.from == InstructionFrom::Project;
            found.retain(|(_, i)| i.path != AGENTS_FILE || !is_own(i));
        }
        let place = |source: InstructionSource| state.order.iter().position(|s| *s == source);
        // Rules by their priority, and after them what has none.
        found.sort_by_key(|(source, i)| {
            let rank = i.priority.map(|p| u8::MAX - p);
            let is_own = i.from == InstructionFrom::Lodestone;
            (is_own, place(*source), rank.is_none(), rank, i.name.clone())
        });
        Ok(found.into_iter().map(|(_, i)| i).collect())
    }
}

/// What a file of the library gives to a session that works on `path`.
fn from_library(
    file: &FileLook,
    items: &[LibraryItem],
    folder: &str,
    path: &str,
) -> Vec<(InstructionSource, Instruction)> {
    // Such a file is the project's own.
    if matches!(file.state, FileState::Yours | FileState::Refused) {
        return vec![];
    }
    // A session gets it also when somebody deleted the file: it does not need one.
    let is_gone = file.before.is_none();
    let after = file.after.as_deref();
    let Some(after) = after.or(file.library.as_deref().filter(|_| is_gone)) else {
        return vec![];
    };
    let instruction = |from, name: &str, text: &str| Instruction {
        from,
        name: name.to_owned(),
        item_id: None,
        path: file.path.clone(),
        priority: None,
        text: text.trim().to_owned(),
        by_hand: file.state.is_kept() && !is_gone,
    };
    if [ORDER_FILE, LOOKUP_FILE].contains(&file.path.as_str()) {
        let own = instruction(InstructionFrom::Lodestone, &file.path, after);
        return vec![(InstructionSource::WorkspaceRules, own)];
    }
    let of_file = |i: &&LibraryItem| file.items.contains(&i.id);
    let made_from: Vec<&LibraryItem> = items.iter().filter(of_file).collect();
    match (&file.wanted, &made_from[..]) {
        (Some(Content::Whole(_)), [item]) => {
            let ItemBody::Rule { priority, .. } = item.body else {
                return vec![];
            };
            let Some((source, from, text)) =
                rule_text(after, |paths| covers_in(paths, folder, path))
            else {
                return vec![];
            };
            let rule = Instruction {
                item_id: Some(item.id.clone()),
                priority: Some(priority),
                ..instruction(from, &item.name, text)
            };
            vec![(source, rule)]
        }
        (Some(Content::Part(_)), items) => {
            let part = Parted::new(after).ok().and_then(|p| p.part);
            let texts = match file.state.is_kept() && !is_gone {
                true => vec![instruction(
                    InstructionFrom::Instructions,
                    &file.path,
                    part.unwrap_or_default(),
                )],
                false => items
                    .iter()
                    .map(|item| Instruction {
                        item_id: Some(item.id.clone()),
                        ..instruction(
                            InstructionFrom::Instructions,
                            &item.name,
                            item.body.text().unwrap_or_default(),
                        )
                    })
                    .collect(),
            };
            let source = InstructionSource::WorkspaceRules;
            texts.into_iter().map(|text| (source, text)).collect()
        }
        _ => vec![],
    }
}

/// The text of a rule, when it is for this file. Claude Code skips one whose fields are broken.
fn rule_text(
    file: &str,
    covers: impl Fn(&[String]) -> bool,
) -> Option<(InstructionSource, InstructionFrom, &str)> {
    let (paths, text) = split_rule(file);
    let paths = paths?;
    if !covers(&paths) {
        return None;
    }
    Some(match paths.is_empty() {
        true => (
            InstructionSource::WorkspaceRules,
            InstructionFrom::WholeRule,
            text,
        ),
        false => (
            InstructionSource::ScopedRules,
            InstructionFrom::ScopedRule,
            text,
        ),
    })
}

/// What the project itself says in one of its files. Lodestone's part of it is left out.
fn from_project(
    root: &Path,
    file: &str,
    looked: Option<&FileLook>,
    path: &str,
) -> Option<(InstructionSource, Instruction)> {
    let is_ours = |f: &FileLook| matches!(f.wanted, Some(Content::Whole(_)));
    if looked
        .is_some_and(|f| is_ours(f) && !matches!(f.state, FileState::Yours | FileState::Refused))
    {
        return None;
    }
    let disk = read_file(root, file).ok().flatten()?;
    let own = Parted::new(&disk).map_or(disk.clone(), |p| p.own());
    let (source, text) = match file.starts_with(RULES) {
        true => rule_text(&own, |paths| rule_covers(paths, path))
            .map(|(source, _, text)| (source, text))?,
        false => (InstructionSource::WorkspaceRules, own.as_str()),
    };
    let text = text.trim();
    let instruction = Instruction {
        from: InstructionFrom::Project,
        name: file.to_owned(),
        item_id: None,
        path: file.to_owned(),
        priority: None,
        text: text.to_owned(),
        by_hand: false,
    };
    (!text.is_empty()).then_some((source, instruction))
}

/// The files of the project that Claude Code reads for a file at `path`, if they are there.
fn own_files(root: &Path, path: &str) -> Vec<String> {
    let mut files: Vec<String> = [CLAUDE_FILE, CLAUDE_IN_FOLDER, CLAUDE_LOCAL, AGENTS_FILE]
        .map(String::from)
        .into();
    // Those further in come when a file there is read.
    let ends = path.match_indices('/').map(|(at, _)| at);
    files.extend(ends.map(|at| format!("{}/{CLAUDE_FILE}", &path[..at])));
    let mut folders = vec![RULES.to_owned()];
    let mut rules = Vec::new();
    while let Some(folder) = folders.pop() {
        let names: Vec<&str> = folder.split('/').collect();
        let Ok(Some(place)) = lodestone_files::folder(root, &names, false) else {
            continue;
        };
        for entry in std::fs::read_dir(place).into_iter().flatten().flatten() {
            let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && folders.len() < MOST_RULES => folders.push(name),
                Ok(kind) if kind.is_file() && name.ends_with(".md") => rules.push(name),
                _ => {}
            }
        }
        if rules.len() > MOST_RULES {
            break;
        }
    }
    rules.sort();
    files.extend(rules);
    files
}

/// Whether Claude Code reads `AGENTS.md` when the library is applied (decision D57).
fn agents_are_read(root: &Path, files: &[FileLook]) -> bool {
    let text = |path: &str| match files.iter().find(|f| f.path == path) {
        Some(file) => file.after.clone().unwrap_or_default(),
        None => read_file(root, path).ok().flatten().unwrap_or_default(),
    };
    let mut readers = [CLAUDE_FILE, CLAUDE_IN_FOLDER, CLAUDE_LOCAL]
        .map(text)
        .to_vec();
    readers.retain(|text| !text.trim().is_empty());
    readers.is_empty() || readers.iter().any(|text| names_agents(text))
}

/// A path as the user writes it, from the project's folder. The error says what is wrong with it.
fn inside(root: &Path, path: &str) -> Result<String> {
    let path = path.trim().replace('\\', "/");
    let root = root.to_string_lossy().replace('\\', "/");
    let path = path.strip_prefix(&format!("{root}/")).unwrap_or(&path);
    let path = path.trim_start_matches("./");
    if path.starts_with('/') || path.split('/').any(|part| part == "..") {
        return Err(LibraryError::Outside(path.to_owned()));
    }
    Ok(path.to_owned())
}
