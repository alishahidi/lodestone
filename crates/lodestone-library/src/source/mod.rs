//! Where items come from: a folder, a git address, or Lodestone itself. Everything is read into memory
//! first, so that the user sees each item before it joins the library.

mod above;
mod built_in;
mod claude;
mod compare;
mod export;
mod names;
mod pack;
mod scan;
mod settings;
mod tree;

use std::path::{Component, Path, PathBuf};

use lodestone_domain::text::{is_hidden, make_visible, visible};
use lodestone_domain::{ItemBody, SourceKind};
use lodestone_git::{check_address, copy};
use lodestone_store::SourceDraft;

use crate::apply::{LibraryError, Result};
use tree::Tree;

pub use above::folder_above;
pub use compare::{beside_library, take, FoundLook, FoundState, LookBeside};
pub use export::{draft_pack, for_pack, write_pack, PackDraft};
pub use scan::{Finding, FindingKind, Known as KnownHere};

/// Most items of one source.
const MAX_ITEMS: usize = 1_000;

/// An item in a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its name.
    pub name: String,
    /// What it says.
    pub body: ItemBody,
    /// The file it is from, from the folder of the source.
    pub place: String,
    /// What the user should know, such as a file that was left out.
    pub notes: Vec<String>,
}

/// Everything that a source has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLook {
    /// The source.
    pub source: SourceDraft,
    /// Its items.
    pub items: Vec<Found>,
    /// What the user should know about the source as a whole.
    pub notes: Vec<String>,
    /// Whether it is written by Lodestone. Other files know no priorities.
    pub is_pack: bool,
}

/// Items and notes while a source is read.
#[derive(Debug, Default)]
struct Gathered {
    items: Vec<Found>,
    notes: Vec<String>,
}

/// Reads a source. Nothing is written, and no program of it is started.
pub async fn look_at(kind: SourceKind, address: &str) -> Result<SourceLook> {
    match kind {
        SourceKind::BuiltIn => Ok(built_in::look()),
        SourceKind::Folder => {
            let folder = PathBuf::from(address);
            let name = folder.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = match name.as_deref() {
                // `~/.claude` says nothing about whose it is.
                Some(".claude") | None => "Claude Code setup".to_owned(),
                Some(name) => name.to_owned(),
            };
            read(folder, address, SourceKind::Folder, name, None).await
        }
        SourceKind::Git => {
            check_address(address)?;
            let into = tempfile::tempdir().map_err(|e| {
                LibraryError::Source(format!(
                    "There is no place for a copy of the repository: {e}"
                ))
            })?;
            let copied = copy(address, into.path()).await?;
            let name = address.trim_end_matches('/').rsplit(['/', ':']).next();
            let name = name.unwrap_or(address).trim_end_matches(".git").to_owned();
            let folder = into.path().to_owned();
            let mut look = read(folder, address, kind, name, Some(copied.commit)).await?;
            if copied.too_large > 0 {
                let what = match copied.too_large {
                    1 => "One file of the repository is".to_owned(),
                    n => format!("{n} files of the repository are"),
                };
                look.notes
                    .push(format!("{what} larger than 1 MB and left out."));
            }
            Ok(look)
        }
    }
}

/// What the user typed, as a kind of place and its address: `~/setup`, `/srv/setup` or a git address.
pub fn place_of(typed: &str) -> Result<(SourceKind, String)> {
    let typed = typed.trim();
    let wrong = |why: &str| Err(LibraryError::Source(why.into()));
    if typed.is_empty() {
        return wrong("Choose a folder, or write a git address.");
    }
    let home = typed.strip_prefix("~").and_then(|rest| {
        let rest = rest
            .strip_prefix(['/', '\\'])
            .or(rest.is_empty().then_some(""))?;
        Some(std::env::home_dir()?.join(rest))
    });
    let path = home.unwrap_or_else(|| PathBuf::from(typed));
    if path.is_absolute() {
        if path.components().any(|c| c == Component::ParentDir) {
            return wrong("Write the path of the folder without \"..\".");
        }
        // The same folder is the same source, also with a `/` at its end.
        let path: PathBuf = path.components().collect();
        return Ok((SourceKind::Folder, path.to_string_lossy().into_owned()));
    }
    let is_address = typed.contains("://") || typed.contains('@') || typed.contains("::");
    if !is_address {
        return wrong("Write the whole path of a folder, or a git address such as https://git.example.com/team/pack.git.");
    }
    check_address(typed)?;
    Ok((SourceKind::Git, typed.trim_end_matches('/').to_owned()))
}

async fn read(
    folder: PathBuf,
    address: &str,
    kind: SourceKind,
    name: String,
    revision: Option<String>,
) -> Result<SourceLook> {
    let source = SourceDraft {
        kind,
        address: address.to_owned(),
        name,
        revision,
    };
    let work = tokio::task::spawn_blocking(move || read_now(&folder, source));
    work.await
        .map_err(|e| LibraryError::Source(format!("Reading the source stopped: {e}")))?
}

fn read_now(folder: &Path, mut source: SourceDraft) -> Result<SourceLook> {
    // The user's own folder may be a link. What is inside may not.
    let root = folder.canonicalize().ok().filter(|root| root.is_dir());
    let Some(root) = root else {
        let folder = folder.display();
        return Err(LibraryError::Source(format!(
            "There is no folder {folder}."
        )));
    };
    let mut tree = Tree::new(root);
    let pack = pack::read(&mut tree)?;
    let is_pack = pack.is_some();
    let mut found = match pack {
        Some((name, found)) => {
            source.name = name;
            found
        }
        None => claude::read(&mut tree, &source.name),
    };
    if found.items.len() > MAX_ITEMS {
        return Err(LibraryError::Source(format!(
            "There are more than {MAX_ITEMS} items in this source. Choose a smaller folder."
        )));
    }
    found.items.iter_mut().for_each(show_all);
    names::tell_apart(&mut found.items);
    Ok(SourceLook {
        source,
        items: found.items,
        notes: found.notes,
        is_pack,
    })
}

/// Takes the characters out that nobody sees. The model would read words that the user was never shown.
fn show_all(item: &mut Found) {
    let had_some = item.name.contains(is_hidden);
    item.name = visible(&item.name);
    let clean = serde_json::to_value(&item.body).ok().and_then(|mut body| {
        make_visible(&mut body, &[]).then(|| serde_json::from_value(body).ok())?
    });
    let is_cleaned = clean.is_some();
    if let Some(body) = clean {
        item.body = body;
    }
    if had_some || is_cleaned {
        let note = "It had characters that nobody sees, which can hide words from you. They were taken out.";
        item.notes.push(note.to_owned());
    }
}
