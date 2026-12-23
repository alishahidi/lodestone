//! What applying the library would do to a project's folder. Nothing is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lodestone_domain::{InstructionSource, LibraryItem};
use lodestone_files::{folder, is_executable, read, FileError};

use crate::files::{project_files, Content, LibraryFile};
use crate::merge::{merge, FileState, Merge};
use crate::part::{without_texts, Parted};

pub(crate) const CLAUDE_FILE: &str = "CLAUDE.md";
pub(crate) const AGENTS_FILE: &str = "AGENTS.md";
pub(crate) const CLAUDE_IN_FOLDER: &str = ".claude/CLAUDE.md";
pub(crate) const CLAUDE_LOCAL: &str = "CLAUDE.local.md";
/// Makes Claude Code read `AGENTS.md` too.
pub(crate) const READ_AGENTS: &str = "@AGENTS.md\n";

/// What Lodestone wrote last, by path.
pub(crate) type Known = BTreeMap<String, Content>;

/// One file, before and after the library is applied.
#[derive(Debug, Clone, PartialEq)]
pub struct FileLook {
    /// Its path from the project's folder, with `/`.
    pub path: String,
    /// What happens to it.
    pub state: FileState,
    /// Why Lodestone cannot use the file, for the user.
    pub why: Option<String>,
    /// The lines of the project in a file that Lodestone has only a part of.
    pub own_lines: usize,
    /// The ids of the items it is made from.
    pub items: Vec<String>,
    /// Its text now. `None` when it is not there.
    pub before: Option<String>,
    /// Its text after the library is applied.
    pub after: Option<String>,
    /// Its text when the library also wins over what somebody else wrote there.
    pub library: Option<String>,
    /// Whether it can be started as a program after the library is applied.
    pub(crate) executable: bool,
    /// Whether applying the library makes it a program that is none now.
    pub(crate) starts: bool,
    /// What the library says about it.
    pub(crate) wanted: Option<Content>,
    pub(crate) known_after: Option<Content>,
    pub(crate) known_library: Option<Content>,
}

impl FileLook {
    /// How many lines somebody added to the file, and how many they took out, compared with the library.
    pub fn lines_by_hand(&self) -> (usize, usize) {
        let mut added = 0;
        let mut left: Vec<&str> = self
            .library
            .as_deref()
            .unwrap_or_default()
            .lines()
            .collect();
        for line in self.before.as_deref().unwrap_or_default().lines() {
            match left.iter().position(|l| *l == line) {
                Some(at) => drop(left.swap_remove(at)),
                None => added += 1,
            }
        }
        (added, left.len())
    }

    /// Whether applying the library changes the file.
    pub fn is_changed(&self) -> bool {
        self.before != self.after || self.starts
    }
}

/// A project's folder beside the library.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Every file that the library has, or had, by path.
    pub files: Vec<FileLook>,
    /// What the user should know, such as an item that was left out.
    pub notes: Vec<String>,
    /// Names exactly this look. Another folder or library has another one.
    pub stamp: String,
}

pub(crate) fn look(
    root: &Path,
    items: &[LibraryItem],
    order: &[InstructionSource],
    project_id: &str,
    known: &Known,
) -> Look {
    let made = project_files(items, order, project_id);
    let mut notes = made.problems;
    let mut wanted: BTreeMap<String, LibraryFile> = BTreeMap::new();
    for file in made.files {
        wanted.insert(file.path.clone(), file);
    }
    keep_agents_read(root, &mut wanted);
    notes.extend(why_agents_are_not_read(root, &wanted));
    let paths: BTreeSet<&String> = wanted.keys().chain(known.keys()).collect();
    let files = paths
        .into_iter()
        .map(|path| look_at(root, path, known.get(path), wanted.get(path)))
        // Nobody has it any more, so it is no file of the library.
        .filter(|file| file.wanted.is_some() || file.state != FileState::Same)
        .collect::<Vec<_>>();
    let stamp = stamp(&files);
    Look {
        files,
        notes,
        stamp,
    }
}

fn look_at(
    root: &Path,
    path: &str,
    known: Option<&Content>,
    wanted: Option<&LibraryFile>,
) -> FileLook {
    let content = wanted.map(|f| &f.content);
    let mut look = FileLook {
        path: path.to_owned(),
        state: FileState::Refused,
        why: None,
        own_lines: 0,
        items: wanted.map(|f| f.items.clone()).unwrap_or_default(),
        before: None,
        after: None,
        library: None,
        executable: wanted.is_some_and(|f| f.executable),
        starts: false,
        wanted: content.cloned(),
        known_after: known.cloned(),
        known_library: known.cloned(),
    };
    let disk = match read_file(root, path) {
        Ok(disk) => disk,
        Err(e) => {
            look.why = Some(e.to_string());
            return look;
        }
    };
    if let (Some(Content::Part(_)), Some(text)) = (content.or(known), &disk) {
        look.own_lines = Parted::new(text).map_or(0, |p| p.own_lines());
    }
    // The project can say already what several items say, such as after its own file was taken over.
    let told = match (known, wanted, &disk) {
        (None, Some(wanted), Some(text)) => without_texts(text, &wanted.texts),
        _ => None,
    };
    let from = told.as_deref().or(disk.as_deref());
    let both = merge(from, known, content, false).and_then(|stays| {
        let wins = merge(from, known, content, true)?;
        Ok((stays, wins))
    });
    match both {
        Ok((stays, wins)) => {
            let Merge {
                state,
                after,
                known,
            } = stays;
            look.state = state;
            look.after = after;
            look.known_after = known;
            look.library = wins.after;
            look.known_library = wins.known;
        }
        Err(why) => {
            look.why = Some(why);
            look.after = disk.clone();
            look.library = disk.clone();
        }
    }
    if cfg!(unix) && look.state == FileState::Same && look.executable {
        let file = place(root, path, false).ok().flatten();
        look.starts = file.is_some_and(|f| !is_executable(&f));
        if look.starts {
            look.state = FileState::Updated;
        }
    }
    look.before = disk;
    look
}

/// Reads a file of the project. `None` when it, or a folder on the way, is not there.
pub(crate) fn read_file(root: &Path, path: &str) -> Result<Option<String>, FileError> {
    match place(root, path, false)? {
        Some(place) => read(&place),
        None => Ok(None),
    }
}

/// Where a file of the project is. Its folders are made when `create`.
pub(crate) fn place(root: &Path, path: &str, create: bool) -> Result<Option<PathBuf>, FileError> {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    let folders: Vec<&str> = folders.split('/').filter(|f| !f.is_empty()).collect();
    Ok(folder(root, &folders, create)?.map(|folder| folder.join(name)))
}

/// What a file of the project says without Lodestone's part. Nothing for one that cannot be read: that is
/// told when the file is looked at itself.
fn own_text(root: &Path, path: &str) -> String {
    let text = read_file(root, path).ok().flatten().unwrap_or_default();
    match Parted::new(&text) {
        Ok(parted) => parted.own(),
        Err(_) => text,
    }
}

/// Claude Code reads `AGENTS.md` only when there is no `CLAUDE.md`, or when that one names it (decision
/// D57). So a new `CLAUDE.md` must not take away what the project had. It stays so when the user writes
/// something of their own into that file.
fn keep_agents_read(root: &Path, wanted: &mut BTreeMap<String, LibraryFile>) {
    let has = |path: &str| !own_text(root, path).trim().is_empty();
    let is_new = !has(CLAUDE_FILE) && !root.join(CLAUDE_IN_FOLDER).exists();
    let now = read_file(root, CLAUDE_FILE).ok().flatten();
    let names_it = now.as_deref().is_some_and(|text| {
        let part = Parted::new(text).ok().and_then(|p| p.part);
        part.is_some_and(|part| part.starts_with(READ_AGENTS.trim_end()))
    });
    let keeps = names_it && !names_agents(&own_text(root, CLAUDE_FILE));
    let has_agents = wanted.contains_key(AGENTS_FILE) || has(AGENTS_FILE);
    let file = wanted.get_mut(CLAUDE_FILE).map(|f| &mut f.content);
    if let (Some(Content::Part(text)), true, true) = (file, is_new || keeps, has_agents) {
        if !text.starts_with(READ_AGENTS) {
            text.insert_str(0, &format!("{READ_AGENTS}\n"));
        }
    }
}

/// Says when the library has only text for `AGENTS.md`, and a file of the project keeps it from being read.
fn why_agents_are_not_read(root: &Path, wanted: &BTreeMap<String, LibraryFile>) -> Option<String> {
    if !wanted.contains_key(AGENTS_FILE) || wanted.contains_key(CLAUDE_FILE) {
        return None;
    }
    let is_there = |path: &&str| !own_text(root, path).trim().is_empty() || is_link(root, path);
    let readers = [CLAUDE_FILE, CLAUDE_IN_FOLDER, CLAUDE_LOCAL];
    let reader = readers.into_iter().find(is_there)?;
    let names = |path: &str| names_agents(&own_text(root, path)) || leads_to_agents(root, path);
    if readers.into_iter().any(names) {
        return None;
    }
    Some(format!(
        "Claude Code does not read AGENTS.md in this project, because there is a {reader}. Write \
         @AGENTS.md into it, or put the text into the instructions for CLAUDE.md."
    ))
}

pub(crate) fn names_agents(text: &str) -> bool {
    let mut words = text.split_whitespace();
    words.any(|word| {
        word.starts_with('@')
            && word
                .trim_end_matches(['.', ',', ')'])
                .ends_with(AGENTS_FILE)
    })
}

fn is_link(root: &Path, path: &str) -> bool {
    root.join(path)
        .symlink_metadata()
        .is_ok_and(|m| m.is_symlink())
}

/// Some projects have `CLAUDE.md` as a link to `AGENTS.md`.
fn leads_to_agents(root: &Path, path: &str) -> bool {
    let real = |path: &str| root.join(path).canonicalize().ok();
    real(path).is_some_and(|to| Some(to) == real(AGENTS_FILE))
}

/// A name for these files and texts.
fn stamp(files: &[FileLook]) -> String {
    let mut all = String::new();
    for file in files {
        let parts = [&file.before, &file.after, &file.library];
        all.push_str(&format!("{:?}{:?}{parts:?}", file.path, file.state));
    }
    fingerprint(&all)
}

/// A short name for a text (FNV-1a). It must stay the same in later versions: the database keeps it.
pub(crate) fn fingerprint(text: &str) -> String {
    let mix = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325, mix);
    format!("{hash:016x}-{}", text.len())
}
