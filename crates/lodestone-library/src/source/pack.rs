//! A pack: a folder that Lodestone wrote. `pack.json` has everything about the items but their texts.
//! These are files beside it, so that people can read and compare them.

use lodestone_domain::library::slug;
use lodestone_domain::{ItemBody, LibraryKind};
use serde::{Deserialize, Serialize};

use super::tree::{below, Tree};
use super::{Found, Gathered};
use crate::apply::{LibraryError, Result};

/// The file that makes a folder a pack.
pub(super) const PACK_FILE: &str = "pack.json";

/// The form of the pack that this version writes. A newer one can hold what it does not know.
pub(super) const FORMAT: u32 = 1;

/// What `pack.json` says.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Pack {
    pub(super) lodestone_pack: u32,
    pub(super) name: String,
    pub(super) items: Vec<PackItem>,
}

/// One item, with empty texts.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PackItem {
    pub(super) name: String,
    pub(super) body: ItemBody,
}

/// Where the text of an item stands in a pack. Only a skill has a folder of its own for it.
pub(super) fn place_of(name: &str, kind: LibraryKind) -> Option<String> {
    let slug = slug(name);
    Some(match kind {
        LibraryKind::Rule => format!("rules/{slug}.md"),
        LibraryKind::Instructions => format!("instructions/{slug}.md"),
        LibraryKind::Agent => format!("agents/{slug}.md"),
        LibraryKind::Skill => format!("skills/{slug}/SKILL.md"),
        LibraryKind::Command => format!("commands/{slug}.md"),
        LibraryKind::Context => format!("context/{slug}.md"),
        LibraryKind::Template => format!("templates/{slug}.md"),
        LibraryKind::Request => format!("requests/{slug}.http"),
        LibraryKind::Hook | LibraryKind::McpServer => return None,
    })
}

/// The folder with the files that belong to an item.
pub(super) fn folder_of(name: &str, kind: LibraryKind) -> String {
    let folder = if kind == LibraryKind::Hook {
        "hooks"
    } else {
        "skills"
    };
    format!("{folder}/{}", slug(name))
}

/// Reads a pack: its name and its items. `None` when the folder is none.
pub(super) fn read(tree: &mut Tree) -> Result<Option<(String, Gathered)>> {
    let wrong = |why: String| Err(LibraryError::Source(why));
    let Some(text) = tree.text(PACK_FILE).map_err(LibraryError::Source)? else {
        return Ok(None);
    };
    // Other programs have a file of this name too.
    let format = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| value["lodestone_pack"].as_u64());
    let Some(format) = format else {
        return Ok(None);
    };
    if format > u64::from(FORMAT) {
        return wrong(
            "A newer version of Lodestone wrote this pack. Update Lodestone to read it.".into(),
        );
    }
    let pack: Pack = match serde_json::from_str(&text) {
        Ok(pack) => pack,
        Err(e) => return wrong(format!("{PACK_FILE} of this pack cannot be read: {e}")),
    };
    let mut found = Gathered::default();
    for item in pack.items {
        match fill(tree, &item) {
            Ok(item) => found.items.push(item),
            Err(why) => found
                .notes
                .push(format!("\"{}\" was left out: {why}", item.name)),
        }
    }
    let name = pack.name.trim().to_owned();
    let name = if name.is_empty() { "Pack".into() } else { name };
    Ok(Some((name, found)))
}

/// An item with its texts.
fn fill(tree: &mut Tree, item: &PackItem) -> std::result::Result<Found, String> {
    let kind = item.body.kind();
    // The place comes from the name, so that `pack.json` cannot point anywhere else.
    if slug(&item.name).is_empty() {
        return Err("it has no name.".into());
    }
    let mut body = item.body.clone();
    let place = place_of(&item.name, kind);
    if let Some(place) = &place {
        let text = tree.text(place)?;
        body = body.with_text(&text.ok_or_else(|| format!("{place} is not there."))?);
    }
    let folder = folder_of(&item.name, kind);
    for file in item.body.files() {
        let place = below(&folder, &file.path);
        let text = match file.path.split('/').any(|part| part == "..") {
            true => None,
            false => tree.text(&place)?,
        };
        let text = text.ok_or_else(|| format!("{place} is not there."))?;
        body = body.with_file(&file.path, &text);
    }
    Ok(Found {
        name: item.name.clone(),
        body,
        place: place.unwrap_or_else(|| PACK_FILE.to_owned()),
        notes: vec![],
    })
}
