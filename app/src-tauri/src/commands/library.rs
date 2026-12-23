//! `library_*` commands: the items of a workspace's library, and the library in its projects.

use lodestone_domain::{InstructionSource, ItemBody, LibraryItem, Project};
use lodestone_library::{
    find_secret, Choice, FileLook, FileState, Instruction, LibraryError, Look, ProjectLibrary,
    PullTo,
};
use lodestone_store::ItemDraft;
use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Every item of a workspace, also those that only one project has.
#[tauri::command]
pub async fn library_items(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<LibraryItem>> {
    state.store.get_workspace(&workspace_id).await?;
    Ok(state.store.list_library(&workspace_id).await?)
}

/// Its files are committed and shared, so a secret must not get in.
fn refuse_secrets(body: &ItemBody) -> AppResult<()> {
    match find_secret(body) {
        None => Ok(()),
        Some(place) => Err(AppError::new(
            "secret",
            format!(
                "{}{} looks like it holds a secret, such as a key. The library becomes files that are \
                 committed. Write ${{NAME}} instead, and keep the value in your environment.",
                place[..1].to_uppercase(),
                &place[1..]
            ),
        )),
    }
}

/// Adds an item to a workspace, or to one project only.
#[tauri::command]
pub async fn library_create(
    state: State<'_, AppState>,
    workspace_id: String,
    project_id: Option<String>,
    name: String,
    used_by: Option<Vec<String>>,
    body: ItemBody,
) -> AppResult<LibraryItem> {
    refuse_secrets(&body)?;
    let draft = ItemDraft {
        name,
        used_by,
        body,
    };
    Ok(match project_id {
        Some(project) => state.store.create_project_item(&project, draft).await?,
        None => {
            state
                .store
                .create_library_item(&workspace_id, draft)
                .await?
        }
    })
}

/// Changes an item. `version` is the one that the user began with.
#[tauri::command]
pub async fn library_update(
    state: State<'_, AppState>,
    id: String,
    version: i64,
    name: String,
    used_by: Option<Vec<String>>,
    body: ItemBody,
) -> AppResult<LibraryItem> {
    refuse_secrets(&body)?;
    let draft = ItemDraft {
        name,
        used_by,
        body,
    };
    Ok(state.store.update_library_item(&id, version, draft).await?)
}

/// Gives a project its own version of an item of the workspace. One that is not `enabled` switches the
/// item off there.
#[tauri::command]
pub async fn library_override(
    state: State<'_, AppState>,
    id: String,
    project_id: String,
    body: ItemBody,
    enabled: bool,
) -> AppResult<LibraryItem> {
    refuse_secrets(&body)?;
    let store = &state.store;
    let own = store.override_library_item(&id, &project_id, body).await?;
    if !enabled {
        store.set_library_item_enabled(&own.id, false).await?;
    }
    Ok(store.get_library_item(&own.id).await?)
}

/// Switches an item on or off.
#[tauri::command]
pub async fn library_set_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> AppResult<()> {
    Ok(state.store.set_library_item_enabled(&id, enabled).await?)
}

/// Deletes an item. Files that it became stay until the library is applied again.
#[tauri::command]
pub async fn library_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    Ok(state.store.delete_library_item(&id).await?)
}

/// Which source of instructions wins, the strongest first.
#[tauri::command]
pub async fn library_order(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<InstructionSource>> {
    Ok(state.store.instruction_order(&workspace_id).await?)
}

/// Changes which source of instructions wins.
#[tauri::command]
pub async fn library_set_order(
    state: State<'_, AppState>,
    workspace_id: String,
    order: Vec<InstructionSource>,
) -> AppResult<()> {
    Ok(state
        .store
        .set_instruction_order(&workspace_id, &order)
        .await?)
}

/// One file of a project beside the library.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct LibraryFileState {
    /// Its path from the project's folder.
    pub path: String,
    /// What applying the library does to it.
    pub state: FileState,
    /// Why Lodestone cannot use the file.
    pub why: Option<String>,
    /// Whether applying the library changes it, also without "replace".
    pub changes: bool,
    /// The project's own lines in it, when Lodestone has only a part of it.
    pub own_lines: usize,
    /// Whether it is there now.
    pub exists: bool,
    /// Lines that somebody added, compared with the library.
    pub added: usize,
    /// Lines that somebody took out, compared with the library.
    pub removed: usize,
    /// Why a change by hand cannot be taken into the library. `None` when it can.
    pub not_pulled: Option<String>,
}

impl LibraryFileState {
    fn new(file: &FileLook, items: &[LibraryItem]) -> Self {
        let (added, removed) = match file.state.is_kept() {
            true => file.lines_by_hand(),
            false => (0, 0),
        };
        Self {
            path: file.path.clone(),
            state: file.state,
            why: file.why.clone(),
            changes: file.is_changed(),
            own_lines: file.own_lines,
            exists: file.before.is_some(),
            added,
            removed,
            not_pulled: file.why_not_pulled(items),
        }
    }
}

/// The last time that the library was applied to a project.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct LibraryUndo {
    /// Names it for `library_undo`.
    pub id: String,
    /// When it was.
    pub at: i64,
}

/// A project beside the library.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ProjectLibraryState {
    /// The project.
    pub project_id: String,
    /// Its name.
    pub name: String,
    /// Why it could not be compared, such as a folder that is gone.
    pub error: Option<String>,
    /// Whether anything in it is from the library.
    pub applied: bool,
    /// Every file of the library, by path.
    pub files: Vec<LibraryFileState>,
    /// What the user should know, such as an item that was left out.
    pub notes: Vec<String>,
    /// Names this look at the project. Only what was seen is written.
    pub stamp: String,
    /// Files that are not in the last commit as they are now, so no task sees them.
    pub uncommitted: Vec<String>,
    /// Those of them that git ignores.
    pub ignored: Vec<String>,
    /// What can be undone.
    pub undo: Option<LibraryUndo>,
}

impl ProjectLibraryState {
    /// A project that could not be compared. One folder that is gone must not hide the others.
    pub(super) fn failed(project: &Project, why: LibraryError) -> Self {
        Self {
            project_id: project.id.clone(),
            name: project.name.clone(),
            error: Some(AppError::from(why).message),
            applied: false,
            files: vec![],
            notes: vec![],
            stamp: String::new(),
            uncommitted: vec![],
            ignored: vec![],
            undo: None,
        }
    }
}

/// Compares every project of a workspace with the library.
#[tauri::command]
pub async fn library_projects(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<ProjectLibraryState>> {
    let items = state.store.list_library(&workspace_id).await?;
    let mut all = Vec::new();
    for project in state.store.list_projects(&workspace_id).await? {
        let found = compare(&state, &project, &items).await;
        all.push(found.unwrap_or_else(|e| ProjectLibraryState::failed(&project, e)));
    }
    Ok(all)
}

async fn compare(
    state: &AppState,
    project: &Project,
    items: &[LibraryItem],
) -> Result<ProjectLibraryState, LibraryError> {
    let look = ProjectLibrary::new(&state.store, project).look().await?;
    state_of(state, project, items, &look).await
}

/// What the user sees of a look at a project. `items` are those of the library it was compared with.
pub(super) async fn state_of(
    state: &AppState,
    project: &Project,
    items: &[LibraryItem],
    look: &Look,
) -> Result<ProjectLibraryState, LibraryError> {
    let library = ProjectLibrary::new(&state.store, project);
    let Look {
        files,
        notes,
        stamp,
    } = look;
    let applied = library.is_applied().await?;
    let uncommitted = match applied {
        true => library.uncommitted(files).await?.unwrap_or_default(),
        false => Default::default(),
    };
    let last = library.last_apply().await?;
    Ok(ProjectLibraryState {
        project_id: project.id.clone(),
        name: project.name.clone(),
        error: None,
        applied,
        files: files
            .iter()
            .map(|f| LibraryFileState::new(f, items))
            .collect(),
        notes: notes.clone(),
        stamp: stamp.clone(),
        uncommitted: uncommitted.files,
        ignored: uncommitted.ignored,
        undo: last.map(|last| LibraryUndo {
            id: last.id,
            at: last.created_at,
        }),
    })
}

/// The texts of one file, to compare them.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct LibraryFileTexts {
    /// Now. `None` when it is not there.
    pub before: Option<String>,
    /// After the library is applied.
    pub after: Option<String>,
    /// When the library also wins over what somebody else wrote there.
    pub library: Option<String>,
}

/// Reads one file of a project beside the library.
#[tauri::command]
pub async fn library_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> AppResult<LibraryFileTexts> {
    let project = state.store.get_project(&project_id).await?;
    let look = ProjectLibrary::new(&state.store, &project).look().await?;
    texts_of(look, &path)
}

/// The texts of one file of a look.
pub(super) fn texts_of(look: Look, path: &str) -> AppResult<LibraryFileTexts> {
    let file = look.files.into_iter().find(|f| f.path == path);
    let file = file.ok_or(LibraryError::Changed)?;
    Ok(LibraryFileTexts {
        before: file.before,
        after: file.after,
        library: file.library,
    })
}

/// What came of applying the library.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct LibraryApplied {
    /// The files that changed.
    pub files: Vec<String>,
    /// The folder with the copies, from the project's folder. `None` when nothing was there before.
    pub backup: Option<String>,
}

/// Writes the library into a project, or only the files in `only`. `replace` names those where it wins over
/// what somebody else wrote. The code is `changed` when something is not as the user has seen it.
#[tauri::command]
pub async fn library_apply(
    state: State<'_, AppState>,
    project_id: String,
    stamp: String,
    only: Option<Vec<String>>,
    replace: Vec<String>,
) -> AppResult<LibraryApplied> {
    let project = state.store.get_project(&project_id).await?;
    let library = ProjectLibrary::new(&state.store, &project);
    let applied = library.apply(&stamp, &Choice { only, replace }).await?;
    Ok(LibraryApplied {
        files: applied.files,
        backup: applied.backup,
    })
}

/// What came of undoing it.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct LibraryUndone {
    /// The files that are as they were.
    pub back: Vec<String>,
    /// Those that somebody changed since. They stayed.
    pub left: Vec<String>,
}

/// Puts the files back as they were before the library was applied the last time.
#[tauri::command]
pub async fn library_undo(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> AppResult<LibraryUndone> {
    let project = state.store.get_project(&project_id).await?;
    let undone = ProjectLibrary::new(&state.store, &project)
        .undo(&id)
        .await?;
    Ok(LibraryUndone {
        back: undone.back,
        left: undone.left,
    })
}

/// Takes what somebody changed by hand into the library, or into a version for this project.
#[tauri::command]
pub async fn library_pull(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    only_here: bool,
    stamp: String,
) -> AppResult<LibraryItem> {
    let project = state.store.get_project(&project_id).await?;
    let to = match only_here {
        true => PullTo::ThisProject,
        false => PullTo::Library,
    };
    let library = ProjectLibrary::new(&state.store, &project);
    Ok(library.pull(&path, to, &stamp).await?)
}

/// What a session that works on a file is told when the library is applied, the strongest first.
#[tauri::command]
pub async fn library_effective(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> AppResult<Vec<Instruction>> {
    let project = state.store.get_project(&project_id).await?;
    let library = ProjectLibrary::new(&state.store, &project);
    Ok(library.instructions_for(&path).await?)
}
