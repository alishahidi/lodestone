//! `library_*` commands about where items come from. A source is read into memory, the user sees each
//! item beside the library, and only then something is taken.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lodestone_domain::{Id, ItemBody, LibraryKind, LibrarySource, SourceKind, Workspace};
use lodestone_library::{
    beside_library, draft_pack, folder_above, for_pack, look_at, place_of, take, write_pack,
    Finding, FoundState, KnownHere, LibraryError, LookBeside, PackDraft, SourceLook,
};
use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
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

/// Rules in a folder above projects of a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct RulesAbove {
    /// The folder.
    pub folder: String,
    /// The projects that stand in it.
    pub project_ids: Vec<Id>,
    /// What each item is that the library could take from there.
    pub kinds: Vec<LibraryKind>,
}

/// The rules in the folders above the projects of a workspace. It only reads, and takes nothing over.
#[tauri::command]
pub async fn library_rules_above(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<RulesAbove>> {
    let home = std::env::home_dir();
    let mut found: BTreeMap<PathBuf, Vec<Id>> = BTreeMap::new();
    for project in state.store.list_projects(&workspace_id).await? {
        if let Some(folder) = folder_above(Path::new(&project.root_path), home.as_deref()) {
            found.entry(folder).or_default().push(project.id);
        }
    }
    let mut all = vec![];
    for (folder, project_ids) in found {
        let folder = folder.display().to_string();
        // One that cannot be read says so when the user opens it.
        let look = look_at(SourceKind::Folder, &folder).await;
        let items = look.map(|look| look.items).unwrap_or_default();
        let kinds: Vec<_> = items.iter().map(|item| item.body.kind()).collect();
        if !kinds.is_empty() {
            all.push(RulesAbove {
                folder,
                project_ids,
                kinds,
            });
        }
    }
    Ok(all)
}

/// Reads a source and compares it with the library of a workspace, or with an empty one. Nothing is written.
/// Without a `kind` the address is what the user typed: a folder or a git address.
#[tauri::command]
pub async fn library_look_at(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
    kind: Option<SourceKind>,
    address: String,
) -> AppResult<SourceReview> {
    let (kind, address) = match kind {
        Some(kind) => (kind, address),
        None => place_of(&address)?,
    };
    let look = look_at(kind, &address).await?;
    let beside = beside_library(&state.store, workspace_id.as_deref(), &look).await?;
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

/// Makes a workspace and takes these items into its library: both or neither.
#[tauri::command]
pub async fn library_take_into_new(
    state: State<'_, AppState>,
    id: String,
    name: String,
    stamp: String,
    chosen: Vec<u32>,
) -> AppResult<Workspace> {
    let made = state.store.create_workspace(&name, "").await?;
    let taken = library_take(state.clone(), id, made.id.clone(), stamp, chosen).await;
    if let Err(e) = taken {
        state.store.delete_workspace(&made.id).await?;
        return Err(e);
    }
    Ok(made)
}

/// Forgets a source and deletes its items. Gives the names of those that the user changed: they stay.
#[tauri::command]
pub async fn library_remove_source(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<String>> {
    Ok(state.store.remove_library_source(&id).await?)
}

/// Whether the library can go out as a pack.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct PackCheck {
    /// How many items it would have.
    pub items: u32,
    /// What must not leave this computer.
    pub findings: Vec<Finding>,
}

/// The items of these kinds, looked through for what must not leave this computer.
async fn draft(
    state: &AppState,
    workspace_id: &str,
    kinds: Vec<LibraryKind>,
) -> AppResult<PackDraft> {
    let items = state.store.list_library(workspace_id).await?;
    let projects = state.store.list_projects(workspace_id).await?;
    let work = tokio::task::spawn_blocking(move || {
        let roots: Vec<&Path> = projects.iter().map(|p| Path::new(&p.root_path)).collect();
        draft_pack(&for_pack(&items, &kinds), &KnownHere::read(&roots))
    });
    let draft = work.await;
    Ok(draft.map_err(|e| {
        AppError::new("internal", "The check stopped.").with_details(e.to_string())
    })??)
}

/// Looks for secrets and private names in the items of these kinds.
#[tauri::command]
pub async fn library_pack_check(
    state: State<'_, AppState>,
    workspace_id: String,
    kinds: Vec<LibraryKind>,
) -> AppResult<PackCheck> {
    let draft = draft(&state, &workspace_id, kinds).await?;
    Ok(PackCheck {
        items: u32::try_from(draft.len()).unwrap_or(u32::MAX),
        findings: draft.findings,
    })
}

/// Writes the items of these kinds as a pack into a folder of its own inside `folder`, and gives that
/// folder. It is checked again. The code is `secrets` when something was found and `placeholders` is not
/// set, and `pack_exists` when there is a pack already and `replace` is not set.
#[tauri::command]
pub async fn library_pack_export(
    state: State<'_, AppState>,
    workspace_id: String,
    kinds: Vec<LibraryKind>,
    name: String,
    folder: String,
    placeholders: bool,
    replace: bool,
) -> AppResult<String> {
    let draft = draft(&state, &workspace_id, kinds).await?;
    let folder = PathBuf::from(folder);
    let root = write_pack(&folder, &name, &draft, placeholders, replace)?;
    Ok(root.display().to_string())
}
