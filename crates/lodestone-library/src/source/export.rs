//! Writes items of the library as a pack. Nothing that belongs to this computer goes out with them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use lodestone_domain::library::slug;
use lodestone_domain::{ItemBody, LibraryItem, LibraryKind};
use lodestone_files::{at, is_executable, make_executable, write, FileError};
use lodestone_store::{new_id, MAX_NAME_CHARS};

use super::pack::{folder_of, place_of, Pack, PackItem, FORMAT, PACK_FILE};
use super::scan::{scan, Finding, Known};
use super::tree::below;
use crate::apply::{LibraryError, Result};
use crate::look::{place, read_file};
use crate::secret::find_secret;

/// Where the copies of a pack stand that was written over.
const BACKUPS: &str = ".lodestone/backups";

/// A pack that is ready to be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackDraft {
    /// What must not go out as it is.
    pub findings: Vec<Finding>,
    /// Name and body of each item, with placeholders in these places.
    items: Vec<(String, ItemBody)>,
}

impl PackDraft {
    /// How many items it has.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether it has no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// The items of the workspace that go into a pack: those of these kinds that are switched on.
pub fn for_pack<'a>(items: &'a [LibraryItem], kinds: &[LibraryKind]) -> Vec<&'a LibraryItem> {
    let goes =
        |i: &&LibraryItem| i.project_id.is_none() && i.enabled && kinds.contains(&i.body.kind());
    items.iter().filter(goes).collect()
}

/// Looks through the items for what must not leave this computer.
pub fn draft_pack(items: &[&LibraryItem], known: &Known) -> Result<PackDraft> {
    let mut draft = PackDraft {
        findings: vec![],
        items: vec![],
    };
    for item in items {
        let (findings, body) = scan(&item.name, &item.body, known);
        draft.findings.extend(findings);
        let wrong = |why: String| {
            let name = &item.name;
            LibraryError::Source(format!("\"{name}\" cannot go into the pack: {why}"))
        };
        let body = body.checked().map_err(wrong)?;
        // Two ways to look are better than one: this is the one that keeps secrets out of the library.
        if let Some(place) = find_secret(&body) {
            return Err(wrong(format!("{place} holds a secret. Change it first.")));
        }
        draft.items.push((item.name.clone(), body));
    }
    Ok(draft)
}

/// Writes a pack into a folder of its own inside `folder`, and gives that folder. With findings only when
/// `placeholders` may stand there. A pack that is there already is written over only when `replace`, and a
/// copy of each file that changes is kept.
pub fn write_pack(
    folder: &Path,
    name: &str,
    draft: &PackDraft,
    placeholders: bool,
    replace: bool,
) -> Result<PathBuf> {
    let wrong = |why: String| Err(LibraryError::Source(why));
    let name = name.trim();
    let own = slug(name);
    if own.is_empty() || name.contains(char::is_control) || name.chars().count() > MAX_NAME_CHARS {
        return wrong("Give the pack a name with a letter or a digit.".into());
    }
    if draft.is_empty() {
        return wrong("There is nothing to export. Choose at least one kind of item.".into());
    }
    if !draft.findings.is_empty() && !placeholders {
        return Err(LibraryError::Secrets);
    }
    if !folder.is_absolute() || !folder.is_dir() {
        return wrong(format!("There is no folder {}.", folder.display()));
    }
    let root = folder.join(own);
    match root.symlink_metadata() {
        Err(_) => fs::create_dir(&root).map_err(at(&root))?,
        Ok(meta) if !meta.is_dir() => {
            return wrong(format!(
                "{} is there already, and is no folder.",
                root.display()
            ));
        }
        Ok(_) => {}
    }
    let old = files_there(&root)?;
    if old.is_some() && !replace {
        return Err(LibraryError::PackExists(root.display().to_string()));
    }
    let new = files_of(name, draft)?;
    replace_files(&root, &old.unwrap_or_default(), &new)?;
    Ok(root)
}

/// The files of the pack in a folder. `None` for an empty folder. A folder with anything else is refused:
/// it is not ours.
fn files_there(root: &Path) -> Result<Option<BTreeSet<String>>> {
    let mut entries = fs::read_dir(root).map_err(at(root))?;
    if entries.next().is_none() {
        return Ok(None);
    }
    let text = read_file(root, PACK_FILE)?.unwrap_or_default();
    let Ok(pack) = serde_json::from_str::<Pack>(&text) else {
        return Err(LibraryError::Source(format!(
            "{} has other files in it. Choose another folder or another name.",
            root.display()
        )));
    };
    if pack.lodestone_pack > FORMAT {
        return Err(LibraryError::Source(format!(
            "The pack in {} was written by a newer Lodestone, so it stays. Choose another name.",
            root.display()
        )));
    }
    let mut files = BTreeSet::from([PACK_FILE.to_owned()]);
    for item in pack.items.iter().filter(|i| !slug(&i.name).is_empty()) {
        // Somebody else can have written this. A path that is not checked could lead out of the folder.
        let Ok(body) = with_some_text(&item.body).checked() else {
            continue;
        };
        files.extend(
            files_of_item(&item.name, &body)
                .into_iter()
                .map(|(path, ..)| path),
        );
    }
    Ok(Some(files))
}

/// The texts in `pack.json` are empty, and an item without a text is refused.
fn with_some_text(body: &ItemBody) -> ItemBody {
    body.clone().with_text("-")
}

/// Every file of the pack: its text, and whether it is a program.
fn files_of(name: &str, draft: &PackDraft) -> Result<BTreeMap<String, (String, bool)>> {
    let mut files = BTreeMap::new();
    let mut items = Vec::new();
    for (name, body) in &draft.items {
        for (path, text, executable) in files_of_item(name, body) {
            files.insert(path, (text, executable));
        }
        let mut empty = body.clone().with_text("");
        for file in body.files() {
            empty = empty.with_file(&file.path, "");
        }
        items.push(PackItem {
            name: name.clone(),
            body: empty,
        });
    }
    let pack = Pack {
        lodestone_pack: FORMAT,
        name: name.to_owned(),
        items,
    };
    let text = format!("{}\n", serde_json::to_string_pretty(&pack)?);
    files.insert(PACK_FILE.to_owned(), (text, false));
    Ok(files)
}

fn files_of_item(name: &str, body: &ItemBody) -> Vec<(String, String, bool)> {
    let kind = body.kind();
    let mut files = Vec::new();
    if let (Some(path), Some(text)) = (place_of(name, kind), body.text()) {
        files.push((path, text.to_owned(), false));
    }
    let folder = folder_of(name, kind);
    for file in body.files() {
        files.push((
            below(&folder, &file.path),
            file.text.clone(),
            file.executable,
        ));
    }
    files
}

/// Writes the new files and takes away the old ones that are not needed, with a copy of each first.
fn replace_files(
    root: &Path,
    old: &BTreeSet<String>,
    new: &BTreeMap<String, (String, bool)>,
) -> Result<()> {
    let mut changes = Vec::new();
    for path in old.iter().chain(new.keys()).collect::<BTreeSet<_>>() {
        let before = read_file(root, path)?;
        let after = new.get(path);
        let is_program = place(root, path, false)?.is_some_and(|file| is_executable(&file));
        let same_mode = !cfg!(unix) || after.is_none_or(|(_, starts)| *starts == is_program);
        if before.as_ref() != after.map(|(text, _)| text) || !same_mode {
            changes.push((path, before, after));
        }
    }
    let time = new_id();
    for (path, before, _) in &changes {
        if let Some(before) = before {
            put(root, &format!("{BACKUPS}/.gitignore"), "*\n")?;
            put(root, &format!("{BACKUPS}/{time}/{path}"), before)?;
        }
    }
    for (path, _, after) in changes {
        match after {
            // `pack.json` is the last one: until then the folder is what it was.
            Some(_) if path == PACK_FILE => {}
            Some((text, executable)) => {
                // Writing keeps who may start a file, so one that was a program begins anew.
                let old = place(root, path, false)?.filter(|file| is_executable(file));
                if let Some(old) = old.filter(|_| !*executable) {
                    fs::remove_file(&old).map_err(at(&old))?;
                }
                let file = put(root, path, text)?;
                if *executable {
                    make_executable(&file)?;
                }
            }
            None => {
                if let Some(file) = place(root, path, false)? {
                    fs::remove_file(&file).map_err(at(&file))?;
                }
            }
        }
    }
    if let Some((text, _)) = new.get(PACK_FILE) {
        put(root, PACK_FILE, text)?;
    }
    Ok(())
}

fn put(root: &Path, path: &str, text: &str) -> std::result::Result<PathBuf, FileError> {
    let file = place(root, path, true)?.ok_or_else(|| FileError::NotPlain(root.join(path)))?;
    write(&file, text)?;
    Ok(file)
}
