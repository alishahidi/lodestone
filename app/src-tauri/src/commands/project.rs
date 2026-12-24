//! `project_*` commands.

use std::path::{Path, PathBuf};

use lodestone_domain::verify::CheckKind;
use lodestone_domain::{Event, Project, ProjectSettings, Usage, VerifyCommands};
use lodestone_library::holds_secret;
use lodestone_orchestrator::detect;
use lodestone_store::NewProject;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::changes::end_change_plans;
use crate::commands::plan::end_planning;
use crate::commands::task::{check_what_is_left, end_checks, end_work, STOP_LIMIT};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// A project with the numbers shown on its card.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ProjectSummary {
    /// The project.
    pub project: Project,
    /// All tasks.
    pub tasks_total: i64,
    /// Tasks done or skipped.
    pub tasks_done: i64,
    /// Total usage.
    pub usage: Usage,
    /// Tokens counted against budgets (cache reads weighted).
    pub weighted_tokens: i64,
    /// Time of the latest activity.
    pub last_activity: Option<i64>,
}

/// Input for creating a project.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CreateProjectInput {
    /// Owning workspace.
    pub workspace_id: String,
    /// Display name (defaults to the folder name when empty).
    pub name: String,
    /// Absolute folder on disk.
    pub root_path: String,
    /// Optional stack hint.
    pub stack_hint: String,
}

/// Projects of a workspace with their progress and usage.
#[tauri::command]
pub async fn project_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<ProjectSummary>> {
    state.store.get_workspace(&workspace_id).await?;
    let projects = state.store.list_projects(&workspace_id).await?;
    let stats = state.store.project_stats(&workspace_id).await?;
    Ok(projects
        .into_iter()
        .map(|p| {
            let s = stats.iter().find(|s| s.project_id == p.id);
            let usage = s.map(|s| s.usage).unwrap_or_default();
            let weighted = usage.weighted_tokens(p.settings.cache_read_weight);
            ProjectSummary {
                tasks_total: s.map_or(0, |s| s.tasks_total),
                tasks_done: s.map_or(0, |s| s.tasks_done),
                last_activity: s.and_then(|s| s.last_activity),
                usage,
                weighted_tokens: weighted,
                project: p,
            }
        })
        .collect())
}

/// One project.
#[tauri::command]
pub async fn project_get(state: State<'_, AppState>, id: String) -> AppResult<Project> {
    Ok(state.store.get_project(&id).await?)
}

/// Resolves a chosen folder to its one real path: no links, no `..`, no slash at the end.
fn resolve_folder(chosen: &str) -> AppResult<PathBuf> {
    let not_a_folder = || AppError::new("invalid", "Choose an existing folder for the project.");
    let path = Path::new(chosen.trim());
    if !path.is_absolute() || !path.is_dir() {
        return Err(not_a_folder());
    }
    let real = path
        .canonicalize()
        .map_err(|e| not_a_folder().with_details(e.to_string()))?;
    if real.parent().is_none() {
        return Err(AppError::new(
            "invalid",
            "Choose the project's own folder, not the whole disk.",
        ));
    }
    Ok(without_verbatim_prefix(real))
}

/// Windows resolves `C:\code` to `\\?\C:\code`, which many programs do not understand.
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

/// The folder name of a path, used as the default project name.
fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Project".to_owned())
}

/// Creates a project for an existing folder. Settings start from the
/// workspace defaults.
#[tauri::command]
pub async fn project_create(
    state: State<'_, AppState>,
    input: CreateProjectInput,
) -> AppResult<Project> {
    let root = resolve_folder(&input.root_path)?;
    let ws = state.store.get_workspace(&input.workspace_id).await?;
    let settings: ProjectSettings =
        serde_json::from_value(ws.default_settings.clone()).unwrap_or_default();
    let name = if input.name.trim().is_empty() {
        folder_name(&root)
    } else {
        input.name.trim().to_owned()
    };
    let project = state
        .store
        .create_project(&NewProject {
            workspace_id: input.workspace_id,
            name,
            root_path: root.display().to_string(),
            stack_hint: input.stack_hint,
            settings,
        })
        .await?;
    Ok(project)
}

/// The workspace that the first project makes by itself. The user can rename it.
const FIRST_WORKSPACE: &str = "My projects";

/// Adds the first project of a new user, together with a workspace for it. When the folder cannot be used, no empty
/// workspace stays behind.
#[tauri::command]
pub async fn project_create_first(
    state: State<'_, AppState>,
    root_path: String,
) -> AppResult<Project> {
    create_first(&state, &root_path).await
}

/// [`project_create_first`] without the window.
pub async fn create_first(state: &AppState, root_path: &str) -> AppResult<Project> {
    let root = resolve_folder(root_path)?;
    let there = state.store.list_workspaces().await?.into_iter().next();
    let is_new = there.is_none();
    let workspace = match there {
        Some(workspace) => workspace,
        None => state.store.create_workspace(FIRST_WORKSPACE, "").await?,
    };
    let settings = serde_json::from_value(workspace.default_settings.clone()).unwrap_or_default();
    let project = NewProject {
        workspace_id: workspace.id.clone(),
        name: folder_name(&root),
        root_path: root.display().to_string(),
        stack_hint: String::new(),
        settings,
    };
    let made = state.store.create_project(&project).await;
    if made.is_err() && is_new {
        state.store.delete_workspace(&workspace.id).await?;
    }
    Ok(made?)
}

/// Updates a project's name, stack hint and the prefix of its task keys.
#[tauri::command]
pub async fn project_update(
    state: State<'_, AppState>,
    id: String,
    name: String,
    stack_hint: String,
    key_prefix: String,
) -> AppResult<Project> {
    Ok(state
        .store
        .update_project_info(&id, &name, &stack_hint, &key_prefix)
        .await?)
}

/// Replaces a project's settings.
#[tauri::command]
pub async fn project_update_settings(
    state: State<'_, AppState>,
    id: String,
    settings: ProjectSettings,
) -> AppResult<Project> {
    for (name, value) in &settings.variables {
        if holds_secret(&format!("{name}={value}")) {
            let why = format!(
                "The value of {name} looks like a password or a key, and settings are no place for one. Put it into a \
                 file such as .env, and let Lodestone copy that file."
            );
            return Err(AppError::new("invalid", why));
        }
    }
    Ok(state.store.update_project_settings(&id, &settings).await?)
}

/// What Lodestone finds by itself to check the work in a project, without what the user chose. Runs nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, specta::Type)]
pub struct FoundCommands {
    /// What installs what it needs.
    pub setup: Vec<String>,
    /// What builds it. A project with two build tools has two.
    pub build: Vec<String>,
    /// What tests it.
    pub test: Vec<String>,
    /// What lints it.
    pub lint: Vec<String>,
    /// What runs its contract tests.
    pub contract: Vec<String>,
}

/// Looks for the commands of a project in its files.
#[tauri::command]
pub async fn project_found_commands(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<FoundCommands> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let none = VerifyCommands::default();
    let mut found = FoundCommands::default();
    let contract = detect::contract(root, &none, root);
    for command in detect::commands(root, &none, root)
        .into_iter()
        .chain(contract)
    {
        match command.kind {
            CheckKind::Build => found.build.push(command.line),
            CheckKind::Test => found.test.push(command.line),
            CheckKind::Lint => found.lint.push(command.line),
            CheckKind::Contract => found.contract.push(command.line),
            CheckKind::Install => found.setup.push(command.line),
            _ => {}
        }
    }
    Ok(found)
}

/// Deletes a project's records and ends the work on it. Its folder on disk is untouched.
#[tauri::command]
pub async fn project_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.work.stop_look(&id, STOP_LIMIT).await;
    end_work(&state, &id).await?;
    end_planning(&state, &id).await?;
    let workspace = state.store.get_project(&id).await?.workspace_id;
    end_change_plans(&state, &workspace, Some(&id)).await?;
    let changes = end_checks(&state, &id).await?;
    state.store.delete_project(&id).await?;
    check_what_is_left(&state, changes);
    // Others may have waited for one of its tasks.
    state.work.look_again().await;
    Ok(())
}

/// Latest activity of a project (newest first), or across all projects.
#[tauri::command]
pub async fn activity_list(
    state: State<'_, AppState>,
    project_id: Option<String>,
    limit: u32,
) -> AppResult<Vec<Event>> {
    let limit = i64::from(limit.clamp(1, 500));
    Ok(match project_id {
        Some(id) => state.store.list_project_events(&id, limit).await?,
        None => state.store.list_recent_events(limit).await?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_path_keeps_its_usual_form() {
        let plain = |p: &str| without_verbatim_prefix(PathBuf::from(p));
        assert_eq!(plain(r"\\?\C:\code"), PathBuf::from(r"C:\code"));
        assert_eq!(plain(r"\\?\UNC\srv\x"), PathBuf::from(r"\\?\UNC\srv\x"));
        assert_eq!(plain("/home/me/code"), PathBuf::from("/home/me/code"));
    }

    #[test]
    fn default_name_is_folder_name() {
        assert_eq!(folder_name(Path::new("/home/me/gym-app")), "gym-app");
    }
}
