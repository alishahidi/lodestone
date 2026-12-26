//! Goes through the files of a project that people wrote.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use lodestone_context::secrets::is_secret;
use lodestone_files::{read, FileError};

use crate::manifest::{is_manifest, is_requirements};

/// Most files and folders that are looked at in one project.
const MAX_ENTRIES: usize = 60_000;

/// Most that is read of one project, in bytes.
const MAX_ALL: usize = 60_000_000;

/// How deep the folders go.
const MAX_DEPTH: usize = 24;

/// Most files that are named when they could not be read.
const MAX_NAMED: usize = 3;

/// Folders that a program fills, and those of tests: a test sends what others send in real life.
const SKIPPED: [&str; 20] = [
    "node_modules",
    "bower_components",
    "vendor",
    "target",
    "build",
    "dist",
    "out",
    "bin",
    "obj",
    "coverage",
    "venv",
    "site-packages",
    "__pycache__",
    "Pods",
    "test",
    "tests",
    "__tests__",
    "testdata",
    "fixtures",
    "e2e",
];

/// Files that a program writes, and that are often large.
const MADE: [&str; 3] = ["package-lock.json", "composer.lock", "npm-shrinkwrap.json"];

/// Endings of source files.
pub(crate) const SOURCE: [&str; 21] = [
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte", "py", "rs", "go", "java", "kt", "kts",
    "scala", "cs", "rb", "php", "swift", "dart", "groovy",
];

/// Endings of files that hold configuration.
pub(crate) const CONFIG: [&str; 8] = [
    "json",
    "yaml",
    "yml",
    "toml",
    "ini",
    "properties",
    "conf",
    "tfvars",
];

/// What a file is called after the last dot of its name.
pub(crate) fn ending(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or("", |(_, ending)| ending)
}

/// Whether the walk through a project would read the file at this path.
pub(crate) fn is_read(path: &str) -> bool {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut folders = folders.split('/').filter(|f| !f.is_empty());
    folders.all(is_own) && is_wanted(path, name)
}

/// Whether people wrote what is in a folder of this name.
fn is_own(folder: &str) -> bool {
    !folder.starts_with('.') && !SKIPPED.contains(&folder)
}

fn is_wanted(path: &str, name: &str) -> bool {
    let end = ending(name);
    let is_text = SOURCE.contains(&end)
        || CONFIG.contains(&end)
        || ["gradle", "mod"].contains(&end)
        || name == "pom.xml"
        || is_requirements(path);
    is_text && !MADE.contains(&name) && !is_test(name) && !is_secret(path)
}

fn is_test(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
        || stem.ends_with("_test")
        || stem.ends_with("Test")
        || stem.ends_with("Tests")
}

/// A number that is another one when a file changed that says how a project is built or set up. No file is opened.
pub(crate) fn mark(root: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut entries = 0;
    let mut open = vec![(String::new(), 0)];
    while let Some((path, depth)) = open.pop() {
        let Ok(found) = fs::read_dir(root.join(&path)) else {
            continue;
        };
        let mut found: Vec<_> = found.flatten().collect();
        entries += found.len();
        if entries > MAX_ENTRIES {
            break;
        }
        found.sort_by_key(fs::DirEntry::file_name);
        for entry in found {
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            let below = match path.as_str() {
                "" => name.clone(),
                _ => format!("{path}/{name}"),
            };
            if kind.is_dir() && is_own(&name) && depth < MAX_DEPTH {
                open.push((below, depth + 1));
            } else if kind.is_file() && is_set_up(&below, &name) {
                let about = entry.metadata().ok();
                let time = about.as_ref().and_then(|m| m.modified().ok());
                (below, about.map(|m| m.len()), time).hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

/// Whether a file says how a project is built or set up.
fn is_set_up(path: &str, name: &str) -> bool {
    is_wanted(path, name) && (is_manifest(path) || CONFIG.contains(&ending(name)))
}

struct Walk<'a> {
    root: &'a Path,
    name: &'a str,
    /// The folders of the other projects. One can stand in another.
    others: Vec<&'a Path>,
    entries: usize,
    bytes: usize,
    /// Whether nothing was left out for its size.
    is_whole: bool,
    bad: Vec<String>,
}

/// Gives every file of a project that can say something to `visit`, by name. The answer names what was left out.
pub(crate) fn walk(
    root: &Path,
    name: &str,
    roots: &[PathBuf],
    visit: &mut dyn FnMut(&str, &str),
) -> Vec<String> {
    let others = roots.iter().map(PathBuf::as_path);
    let mut walk = Walk {
        root,
        name,
        others: others.filter(|r| *r != root).collect(),
        entries: 0,
        bytes: 0,
        is_whole: true,
        bad: vec![],
    };
    let is_whole = walk.folder("", 0, visit) && walk.is_whole;
    let mut notes = walk.bad;
    if notes.len() > MAX_NAMED {
        let more = notes.len() - MAX_NAMED;
        notes.truncate(MAX_NAMED);
        notes.push(format!("{more} more files of {name} could not be read."));
    }
    if !is_whole {
        notes.push(format!("{name} is very large. Only a part of it was read."));
    }
    notes
}

impl Walk<'_> {
    /// Whether it went to the end.
    fn folder(&mut self, path: &str, depth: usize, visit: &mut dyn FnMut(&str, &str)) -> bool {
        let Ok(entries) = fs::read_dir(self.root.join(path)) else {
            self.bad
                .push(format!("{path} of {} could not be read.", self.name));
            return true;
        };
        let mut names = vec![];
        for entry in entries.flatten() {
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return false;
            }
            // A link is neither a file nor a folder here.
            if let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) {
                names.push((name, kind));
            }
        }
        names.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, kind) in names {
            let below = match path {
                "" => name.clone(),
                _ => format!("{path}/{name}"),
            };
            if kind.is_file() && is_wanted(&below, &name) {
                if !self.file(&below, visit) {
                    return false;
                }
            } else if kind.is_dir() && self.is_open(&below, &name) {
                if depth >= MAX_DEPTH {
                    self.is_whole = false;
                } else if !self.folder(&below, depth + 1, visit) {
                    return false;
                }
            }
        }
        true
    }

    /// Whether a folder is looked into.
    fn is_open(&self, path: &str, name: &str) -> bool {
        is_own(name) && !self.others.contains(&self.root.join(path).as_path())
    }

    fn file(&mut self, path: &str, visit: &mut dyn FnMut(&str, &str)) -> bool {
        match read(&self.root.join(path)) {
            Ok(Some(text)) => {
                self.bytes += text.len();
                if self.bytes > MAX_ALL {
                    return false;
                }
                visit(path, &text);
            }
            // It was deleted just now.
            Ok(None) => {}
            Err(e) => {
                let why = match e {
                    FileError::TooLarge(_) => "is too large and was not read",
                    _ => "could not be read",
                };
                self.bad.push(format!("{path} of {} {why}.", self.name));
            }
        }
        true
    }
}
