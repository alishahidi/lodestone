//! `library_*` commands about where items come from. A source is read into memory, the user sees each
//! item beside the library, and only then something is taken.

use lodestone_domain::{ItemBody, LibraryKind, LibrarySource, SourceKind};
use lodestone_library::{
    beside_library, look_at, place_of, take, FoundState, LibraryError, LookBeside, SourceLook,
};
use serde::Serialize;
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

/// What the library says now, beside an item of a source.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ReviewNow {
    /// The name of the item in the library. It stays.
    pub name: String,
    /// What it says.
    pub body: ItemBody,
}

/// One item of a source, as the user sees it before it is taken.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ReviewItem {
    /// Its name in the source.
    pub name: String,
    /// What it is.
    pub kind: LibraryKind,
    /// The file it is from.
    pub place: String,
    /// What it is for the library.
    pub state: FoundState,
    /// More about the state.
    pub why: Option<String>,
    /// What the user should know, such as a file that was left out.
    pub notes: Vec<String>,
    /// What it would say. `None` when it is refused: it can hold a secret.
    pub body: Option<ItemBody>,
    /// The item of the library that would change.
    pub now: Option<ReviewNow>,
}

/// A source beside the library.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct SourceReview {
    /// Names what was read, for `library_take`.
    pub id: String,
    /// What kind of place it is.
    pub kind: SourceKind,
    /// The folder or the git address.
    pub address: String,
    /// Its name.
    pub name: String,
    /// Its items.
    pub items: Vec<ReviewItem>,
    /// What the user should know about the source as a whole.
    pub notes: Vec<String>,
    /// Items of the library that came from here, and are not here any more.
    pub gone: Vec<String>,
    /// Names what was compared. Only what was seen is taken.
    pub stamp: String,
}

impl SourceReview {
    fn new(id: String, look: &SourceLook, beside: LookBeside) -> Self {
        let items = look.items.iter().zip(beside.items).map(|(found, beside)| {
            let is_refused = beside.state == FoundState::Refused;
            ReviewItem {
                name: found.name.clone(),
                kind: found.body.kind(),
                place: found.place.clone(),
                state: beside.state,
                why: beside.why,
                notes: found.notes.clone(),
                body: (!is_refused).then_some(beside.body),
                now: beside.item.map(|item| ReviewNow {
                    name: item.name,
                    body: item.body,
                }),
            }
        });
        Self {
            id,
            kind: look.source.kind,
            address: look.source.address.clone(),
            name: look.source.name.clone(),
            items: items.collect(),
            notes: look.notes.clone(),
            gone: beside.gone,
            stamp: beside.stamp,
        }
    }
}

/// Where the items of a workspace came from.
#[tauri::command]
pub async fn library_sources(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<LibrarySource>> {
    Ok(state.store.library_sources(&workspace_id).await?)
}

/// Reads a source and compares it with the library of a workspace. Nothing is written. Without a `kind`
/// the address is what the user typed: a folder or a git address.
#[tauri::command]
pub async fn library_look_at(
    state: State<'_, AppState>,
    workspace_id: String,
    kind: Option<SourceKind>,
    address: String,
) -> AppResult<SourceReview> {
    let (kind, address) = match kind {
        Some(kind) => (kind, address),
        None => place_of(&address)?,
    };
    let look = look_at(kind, &address).await?;
    let beside = beside_library(&state.store, Some(&workspace_id), &look).await?;
    let (id, look) = state.looks.keep(look);
    Ok(SourceReview::new(id, &look, beside))
}

/// Takes the items at the places `chosen` into the library of a workspace: all of them or none.
#[tauri::command]
pub async fn library_take(
    state: State<'_, AppState>,
    id: String,
    workspace_id: String,
    stamp: String,
    chosen: Vec<u32>,
) -> AppResult<()> {
    let look = state.looks.get(&id).ok_or(LibraryError::Changed)?;
    let chosen: Vec<usize> = chosen.into_iter().map(|at| at as usize).collect();
    Ok(take(&state.store, &workspace_id, &look, &chosen, &stamp).await?)
}

/// Forgets a source and deletes its items. Gives the names of those that the user changed: they stay.
#[tauri::command]
pub async fn library_remove_source(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<String>> {
    Ok(state.store.remove_library_source(&id).await?)
}
