//! A source beside the library: what is new, what changed, and whose change it was.

use lodestone_domain::library::slug;
use lodestone_domain::{ItemBody, LibraryItem, LibraryKind};
use lodestone_store::{ItemOrigin, Store, TakenItem, MAX_NAME_CHARS};
use serde::Serialize;

use super::{Found, SourceLook};
use crate::apply::{LibraryError, Result};
use crate::look::fingerprint;
use crate::secret::find_secret;

/// What an item of a source is for the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum FoundState {
    /// The library does not have it.
    New,
    /// The library has it, and there is nothing to take.
    Same,
    /// The source changed it, and the user did not.
    Updated,
    /// The library says something else. Taking it gives that item a new version.
    Changed,
    /// It cannot be taken.
    Refused,
}

/// One item of a source beside the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundLook {
    /// What it is for the library.
    pub state: FoundState,
    /// More about the state, for the user.
    pub why: Option<String>,
    /// What the item would say.
    pub body: ItemBody,
    /// The item of the library that it is compared with.
    pub item: Option<LibraryItem>,
}

/// A source beside the library of a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookBeside {
    /// One for each item of the source, in its order.
    pub items: Vec<FoundLook>,
    /// The names of items that came from this source, and that it does not have any more.
    pub gone: Vec<String>,
    /// Names exactly this look. Only what the user has seen is taken.
    pub stamp: String,
}

/// Compares a source with the library of a workspace. Without a workspace the library is empty.
pub async fn beside_library(
    store: &Store,
    workspace_id: Option<&str>,
    look: &SourceLook,
) -> Result<LookBeside> {
    let (mut library, mut origins) = (vec![], vec![]);
    if let Some(workspace) = workspace_id {
        let source = &look.source;
        library = store.list_library(workspace).await?;
        origins = store
            .library_origins(workspace, source.kind, &source.address)
            .await?;
    }
    let mut items: Vec<FoundLook> = Vec::new();
    for (at, found) in look.items.iter().enumerate() {
        let before = look.items[..at].iter().zip(&items);
        let is_twin = before
            .filter(|(_, beside)| beside.state != FoundState::Refused)
            .any(|(other, _)| is_same_file(other.body.kind(), &other.name, found));
        items.push(match is_twin {
            true => refused(found, "Another item of this source would be the same file."),
            false => compare(found, look.is_pack, &library, &origins),
        });
    }
    let is_here = |origin: &&ItemOrigin| {
        let mut all = look.items.iter();
        !all.any(|f| is_from(origin, f))
    };
    let gone = origins.iter().filter(is_here).filter_map(|origin| {
        let item = library.iter().find(|i| i.id == origin.item_id)?;
        Some(item.name.clone())
    });
    let gone = gone.collect();
    let stamp = fingerprint(&format!("{:?}{items:?}{gone:?}", look.source));
    Ok(LookBeside { items, gone, stamp })
}

/// Takes items of a source into the library of a workspace: those at the places in `chosen`, all or none.
/// `stamp` is that of the look which the user has seen.
pub async fn take(
    store: &Store,
    workspace_id: &str,
    look: &SourceLook,
    chosen: &[usize],
    stamp: &str,
) -> Result<()> {
    let beside = beside_library(store, Some(workspace_id), look).await?;
    if beside.stamp != stamp {
        return Err(LibraryError::Changed);
    }
    let mut taken = Vec::new();
    for (at, (found, beside)) in look.items.iter().zip(beside.items).enumerate() {
        let replaces = match beside.state {
            _ if !chosen.contains(&at) => continue,
            FoundState::Same | FoundState::Refused => return Err(LibraryError::Changed),
            FoundState::New => None,
            FoundState::Updated | FoundState::Changed => beside.item.map(|i| (i.id, i.version)),
        };
        taken.push(TakenItem {
            name: found.name.clone(),
            body: beside.body,
            replaces,
        });
    }
    if taken.is_empty() {
        return Err(LibraryError::Source("Choose at least one item.".into()));
    }
    store
        .take_library_items(workspace_id, &look.source, taken)
        .await?;
    Ok(())
}

fn compare(
    found: &Found,
    is_pack: bool,
    library: &[LibraryItem],
    origins: &[ItemOrigin],
) -> FoundLook {
    let body = match found.body.clone().checked() {
        Ok(body) => body,
        Err(why) => return refused(found, &why),
    };
    if let Err(why) = body.slug_for(&found.name) {
        return refused(found, &why);
    }
    if found.name.chars().count() > MAX_NAME_CHARS {
        return refused(found, "Its name is too long.");
    }
    if let Some(place) = find_secret(&body) {
        let why = format!("It looks like {place} holds a secret, such as a key. Write ${{NAME}} there instead, and look again.");
        return refused(found, &why);
    }
    let own = |body: &ItemBody, item: &LibraryItem| match is_pack {
        true => body.clone(),
        false => with_values_of(body.clone(), &item.body),
    };
    let like = |item: &LibraryItem| own(&body, item);
    let state = |state, why: Option<&str>, body, item: &LibraryItem| FoundLook {
        state,
        why: why.map(str::to_owned),
        body,
        item: Some(item.clone()),
    };
    let of_workspace = || library.iter().filter(|i| i.project_id.is_none());

    let origin = origins.iter().find(|o| is_from(o, found));
    let taken = origin.and_then(|o| Some((o, of_workspace().find(|i| i.id == o.item_id)?)));
    if let Some((origin, item)) = taken {
        let (old, new) = (own(&origin.body, item), like(item));
        return if new == item.body {
            state(FoundState::Same, None, new, item)
        } else if old == item.body {
            state(FoundState::Updated, None, new, item)
        } else if old == new {
            let why = "You changed it since. The source still says what it said.";
            state(FoundState::Same, Some(why), new, item)
        } else {
            let why = "You changed it since, and so did the source.";
            state(FoundState::Changed, Some(why), new, item)
        };
    }
    if let Some(item) = of_workspace().find(|i| like(i) == i.body) {
        return state(FoundState::Same, None, item.body.clone(), item);
    }
    let same_file = |i: &&LibraryItem| is_same_file(i.body.kind(), &i.name, found);
    let kind = body.kind();
    // One that came from this source under another name belongs to that item of the source.
    let is_other = |i: &LibraryItem| origins.iter().any(|o| o.item_id == i.id);
    let same_kind = |i: &&LibraryItem| i.body.kind() == kind && !is_other(i);
    if let Some(item) = of_workspace().filter(same_kind).find(same_file) {
        return state(FoundState::Changed, None, like(item), item);
    }
    if let Some(item) = library.iter().find(same_file) {
        let what = item.body.kind().as_str().replace('_', " ");
        let owner = match item.project_id {
            Some(_) => "A project",
            None => "The library",
        };
        let why = format!(
            "{owner} has \"{}\" ({what}) already. It would be the same file.",
            item.name
        );
        return refused(found, &why);
    }
    FoundLook {
        state: FoundState::New,
        why: None,
        body,
        item: None,
    }
}

fn refused(found: &Found, why: &str) -> FoundLook {
    FoundLook {
        state: FoundState::Refused,
        why: Some(why.to_owned()),
        body: found.body.clone(),
        item: None,
    }
}

fn is_from(origin: &ItemOrigin, found: &Found) -> bool {
    origin.body.kind() == found.body.kind() && slug(&origin.name) == slug(&found.name)
}

/// Whether an item would be the same file as this one of a source. A skill hides a command.
fn is_same_file(kind: LibraryKind, name: &str, found: &Found) -> bool {
    let one = |kind| match kind {
        LibraryKind::Command => LibraryKind::Skill,
        other => other,
    };
    one(kind) == one(found.body.kind()) && slug(name) == slug(&found.name)
}

/// The same with the values that only the library knows. Claude Code's own files do not have them, so a
/// source does not take them back.
fn with_values_of(mut body: ItemBody, item: &ItemBody) -> ItemBody {
    match (&mut body, item) {
        (ItemBody::Rule { priority, .. }, ItemBody::Rule { priority: own, .. }) => *priority = *own,
        (ItemBody::Skill { tags, .. }, ItemBody::Skill { tags: own, .. }) if tags.is_empty() => {
            tags.clone_from(own);
        }
        _ => {}
    }
    body
}
