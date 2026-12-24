//! Commands that open folders in the user's own programs, and with which they work on a task by hand.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lodestone_domain::Task;
use lodestone_git::Git;
use lodestone_orchestrator::by_hand::folder_of;
use lodestone_orchestrator::guard::Programs;
use lodestone_orchestrator::own::{listen, OwnSession};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::error::{AppError, AppResult};
use crate::events::WorkChangedEvent;
use crate::open_with::{open, open_page, OpenCommands, OpenWith};
use crate::state::AppState;

/// App-settings key for the user's commands.
const OPEN_KEY: &str = "open_with";
/// How often to look whether a terminal has taken a task.
const LOOK: Duration = Duration::from_secs(2);

/// Whose folder is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum FolderOf {
    /// The project's own folder.
    Project(String),
    /// The folder in which a task is worked on.
    Task(String),
}

/// The user's commands for their editor, terminal and file manager.
pub(super) async fn open_commands(state: &AppState) -> AppResult<OpenCommands> {
    Ok(state.store.get_setting(OPEN_KEY).await?.unwrap_or_default())
}

/// Saves those commands.
#[tauri::command]
pub async fn settings_set_open_with(
    state: State<'_, AppState>,
    commands: OpenCommands,
) -> AppResult<()> {
    Ok(state.store.set_setting(OPEN_KEY, &commands).await?)
}

/// Opens the folder of a project or of a task in the editor, a terminal or the file manager.
#[tauri::command]
pub async fn folder_open(
    state: State<'_, AppState>,
    of: FolderOf,
    with: OpenWith,
) -> AppResult<()> {
    let folder = match of {
        FolderOf::Project(id) => PathBuf::from(state.store.get_project(&id).await?.root_path),
        FolderOf::Task(id) => {
            let task = state.store.get_task(&id).await?;
            let folder = folder_of(&state.store, &Git, state.data_dir(), &task).await?;
            let why = format!(
                "{} has no folder now. It gets one when it is worked on.",
                task.key
            );
            folder.ok_or_else(|| AppError::new("no_folder", why))?
        }
    };
    let commands = open_commands(&state).await?;
    open(with, &commands, &folder, &[]).map_err(|why| AppError::new("not_opened", why))
}

/// Opens a web page in the user's browser, after they clicked on its address.
#[tauri::command]
pub async fn link_open(url: String) -> AppResult<()> {
    open_page(&url).map_err(|why| AppError::new("not_opened", why))
}

/// Opens a terminal in which the user goes on with a task by hand: `lodestone open` with its id. The task is with them
/// as soon as that program has taken it.
#[tauri::command]
pub async fn task_by_hand(state: State<'_, AppState>, task_id: String) -> AppResult<()> {
    let task = state.store.get_task(&task_id).await?;
    let project = state.store.get_project(&task.project_id).await?;
    let program = Programs::terminal().map_err(|why| AppError::new("incomplete", why))?;
    let inside: Vec<OsString> = vec![
        program.into(),
        "open".into(),
        task_id.into(),
        "--data".into(),
        state.data_dir().into(),
        "--hold".into(),
    ];
    let commands = open_commands(&state).await?;
    let root = Path::new(&project.root_path);
    open(OpenWith::Terminal, &commands, root, &inside).map_err(|why| {
        let own = format!("In a terminal of your own: lodestone open {}", task.key);
        AppError::new("not_opened", why).with_details(own)
    })
}

/// Takes a task back from the user. Its work is checked when the project goes on.
#[tauri::command]
pub async fn task_give_back(state: State<'_, AppState>, task_id: String) -> AppResult<Task> {
    Ok(state
        .work
        .give_back(&Git, state.data_dir(), &task_id)
        .await?)
}

/// Refuses to delete a project while the user works on one of its tasks: their work is in its folder.
pub(super) async fn refuse_while_with_you(state: &AppState, project_id: &str) -> AppResult<()> {
    let with_you = state.store.tasks_with_you().await?;
    let Some((id, _)) = with_you.iter().find(|(_, project)| project == project_id) else {
        return Ok(());
    };
    let key = state.store.get_task(id).await?.key;
    let why =
        format!("{key} is with you, and its folder would be deleted too. Give it back first.");
    Err(AppError::new("with_you", why))
}

/// The sessions that the user started themselves and that run now, in all folders.
#[tauri::command]
pub async fn own_sessions(state: State<'_, AppState>) -> AppResult<Vec<OwnSession>> {
    Ok(state.own.now())
}

/// Listens for sessions that the user starts with `lodestone claude`.
pub fn listen_for_own(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (data, own) = (state.data_dir().to_owned(), state.own.clone());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = listen(&data, own).await {
            tracing::warn!(error = %e, "sessions of the user are not seen");
        }
    });
}

/// Tells the window when a terminal took a task. That is another program, so only the database says it.
pub fn follow(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut before = Vec::new();
        loop {
            let now = app.state::<AppState>().store.tasks_with_you().await;
            match now {
                Ok(now) if now != before => {
                    let changed = now.iter().filter(|t| !before.contains(t));
                    let gone = before.iter().filter(|t| !now.contains(t));
                    for (_, project_id) in changed.chain(gone) {
                        let project_id = project_id.clone();
                        if let Err(e) = (WorkChangedEvent { project_id }).emit(&app) {
                            tracing::warn!(error = %e, "failed to tell the window about a task");
                        }
                    }
                    before = now;
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "the tasks with the user were not read"),
            }
            tokio::time::sleep(LOOK).await;
        }
    });
}
