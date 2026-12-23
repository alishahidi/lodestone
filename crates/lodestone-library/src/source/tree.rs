//! Reads a folder that can be a stranger's: no links, no devices, and never more than a library needs.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use lodestone_context::secrets::is_secret;
use lodestone_domain::library::MAX_FILES;
use lodestone_domain::ItemFile;
use lodestone_files::{at, folder, is_executable, FileError};

use crate::look::{place, read_file};

/// Most that is read from one source, in bytes.
const MAX_ALL: usize = 20_000_000;

/// Most names that are read of one folder.
const MAX_NAMES: usize = 2_000;

/// How deep the folders of one item go.
const MAX_DEPTH: usize = 8;

/// Folders that a program fills, and nobody wrote for a skill.
const MADE: [&str; 5] = [".git", "node_modules", "__pycache__", ".venv", ".lodestone"];

/// A folder to read from.
pub(super) struct Tree {
    root: PathBuf,
    /// Bytes read so far.
    read: usize,
}

/// What stands in a folder.
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) is_folder: bool,
}

/// The files below a folder, and why some are missing.
#[derive(Default)]
pub(super) struct Beside {
    pub(super) files: Vec<ItemFile>,
    pub(super) notes: Vec<String>,
}

impl Tree {
    pub(super) fn new(root: PathBuf) -> Self {
        Self { root, read: 0 }
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// The text of a file. `None` when it is not there. The error says why it was left out.
    pub(super) fn text(&mut self, path: &str) -> Result<Option<String>, String> {
        let text = read_file(&self.root, path).map_err(|e| left_out(path, &e))?;
        self.read += text.as_ref().map_or(0, String::len);
        if self.read > MAX_ALL {
            return Err(format!(
                "{path} was left out: there is too much in this source."
            ));
        }
        Ok(text)
    }

    /// What stands in a folder, by name. Nothing when it is not there. The notes name the links.
    pub(super) fn entries(&self, path: &str, notes: &mut Vec<String>) -> Vec<Entry> {
        let names: Vec<&str> = path.split('/').filter(|n| !n.is_empty()).collect();
        let list = || -> Result<Vec<fs::DirEntry>, FileError> {
            let Some(found) = folder(&self.root, &names, false)? else {
                return Ok(vec![]);
            };
            let entries = fs::read_dir(&found).map_err(at(&found))?;
            let entries: Result<Vec<_>, _> = entries.take(MAX_NAMES).collect();
            entries.map_err(at(&found))
        };
        let found = match list() {
            Ok(found) => found,
            Err(e) => {
                notes.push(left_out(path, &e));
                return vec![];
            }
        };
        let mut entries = Vec::new();
        for entry in found {
            // A name that is no text cannot be the file of an item.
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            match entry.file_type() {
                Ok(kind) if kind.is_dir() || kind.is_file() => entries.push(Entry {
                    name,
                    is_folder: kind.is_dir(),
                }),
                Ok(kind) if kind.is_symlink() => {
                    let whole = below(path, &name);
                    notes.push(format!("{whole} is a link, so it was left out."));
                }
                _ => {}
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        entries
    }

    /// One file that belongs to an item, as `name`. The error says why it was left out.
    pub(super) fn file(&mut self, path: &str, name: &str) -> Result<Option<ItemFile>, String> {
        if is_secret(name) {
            return Err(format!(
                "{name} was left out: such a file can hold secrets."
            ));
        }
        let Some(text) = self.text(path)? else {
            return Ok(None);
        };
        let executable = place(&self.root, path, false)
            .ok()
            .flatten()
            .is_some_and(|p| is_executable(&p));
        Ok(Some(ItemFile {
            path: name.to_owned(),
            text,
            executable,
        }))
    }

    /// The files below a folder, without `except`.
    pub(super) fn beside(&mut self, base: &str, except: &str) -> Beside {
        let mut found = Beside::default();
        let mut folders = vec![(String::new(), 0)];
        while let Some((inside, depth)) = folders.pop() {
            for entry in self.entries(&below(base, &inside), &mut found.notes) {
                let name = below(&inside, &entry.name);
                if name == except || entry.name == ".DS_Store" {
                    continue;
                }
                if entry.is_folder {
                    if MADE.contains(&entry.name.as_str()) {
                        found.notes.push(format!("The folder {name} was left out."));
                    } else if depth < MAX_DEPTH {
                        folders.push((name, depth + 1));
                    }
                    continue;
                }
                match self.file(&below(base, &name), &name) {
                    Ok(file) => found.files.extend(file),
                    Err(why) => found.notes.push(why),
                }
                // One too many, so that the check of the item says so.
                if found.files.len() > MAX_FILES {
                    return found;
                }
            }
        }
        found.files.sort_by(|a, b| a.path.cmp(&b.path));
        found
    }
}

/// A path below another one. Both can be empty.
pub(super) fn below(path: &str, name: &str) -> String {
    match (path, name) {
        ("", _) => name.to_owned(),
        (_, "") => path.to_owned(),
        _ => format!("{path}/{name}"),
    }
}

/// Why something was not read, without the place of the source on this computer.
fn left_out(path: &str, error: &FileError) -> String {
    let why = match error {
        FileError::NotPlain(_) => "it is a link, or no ordinary file",
        FileError::TooLarge(_) => "it is larger than 1 MB",
        FileError::Io { source, .. } if source.kind() == ErrorKind::InvalidData => {
            "it is not a text"
        }
        FileError::Io { .. } => "it cannot be read",
    };
    format!("{path} was left out: {why}.")
}
