//! What a request asks for, before anything of it happens. The answer is only shown: the user starts the work, and clicks every
//! step of git.

use std::collections::HashSet;
use std::path::Path;

use lodestone_context::secrets::mask;
use lodestone_domain::understand::{Asked, AskedStep, Understood};
use lodestone_domain::Project;
use lodestone_orchestrator::facts::Facts;
use tauri::{AppHandle, State};

use super::branches::{invalid, planner};
use super::detect::to_choose_from;
use super::plan::{announce, follow, Progress};
use crate::active_runs::Job;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// How many of the last tasks are told: a request can be about one of them.
const LAST_TASKS: usize = 5;

/// Its id in [`crate::active_runs::ActiveRuns`]: one request of a project is read at a time.
fn reading_id(project_id: &str) -> String {
    format!("understand-{project_id}")
}

/// Stops the reading of a request. Does nothing when none is read.
#[tauri::command]
pub async fn request_stop_reading(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    state.runs.cancel(&reading_id(&project_id));
    Ok(())
}

/// Says which steps a request asks for. `correction` is what the user said about `before`, the answer until now. How it goes
/// is sent as `plan:progress`. `about` is what the message belongs to, such as the request before it, and what the user chose.
#[tauri::command]
pub async fn request_understand(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    request: String,
    correction: String,
    before: Option<Understood>,
    about: String,
) -> AppResult<Understood> {
    let on_progress = announce(app, project_id.clone());
    let asked = [request.as_str(), correction.as_str(), about.as_str()];
    understand_request(&state, &project_id, asked, before, on_progress).await
}

/// [`request_understand`] without the window: the request, what the user said about the answer `before`, and what it is about.
pub async fn understand_request(
    state: &AppState,
    project_id: &str,
    [request, correction, about]: [&str; 3],
    before: Option<Understood>,
    on_progress: impl FnMut(Progress) + Send,
) -> AppResult<Understood> {
    if request.trim().is_empty() {
        return Err(invalid("Write what you want first."));
    }
    let project = state.store.get_project(project_id).await?;
    let ticket = state.runs.reserve_for(&reading_id(project_id), Job::Sizing);
    let ticket =
        ticket.ok_or_else(|| AppError::new("busy", "Claude Code is reading a request already."))?;
    let (mut told, branches) = standing(state, &project).await;
    let words = [request, correction].join("\n");
    let (choice, mut given, linked) = to_choose_from(state, &project, &words).await?;
    told += &choice;
    given.branches = branches;
    if !about.trim().is_empty() {
        told += &format!("\n\nWhat the message belongs to:\n{}", mask(about.trim()));
    }
    if let Some(before) = before {
        let before = serde_json::to_string(&before)
            .map_err(|e| invalid(format!("The answer before cannot be read. {e}")))?;
        told += &format!("\n\nYour first answer, which the user corrects:\n{before}");
    }
    let planner = planner(state).await?;
    let tell = follow(&ticket, on_progress);
    let answer = planner.understand(&project, request, correction, &told, &given, tell);
    let mut answer = answer.await?;
    let joins = |s: &Asked| matches!(s.step, AskedStep::Get | AskedStep::Merge);
    if answer.steps.iter().any(joins) {
        // A merge can need something of every project that is linked for sure, whether the answer names it or not.
        answer.projects.extend(linked);
        let mut seen = HashSet::new();
        answer.projects.retain(|p| seen.insert(p.name.clone()));
    }
    Ok(answer)
}

/// How the project stands, as text, and its branches. Without git a request can still be about files.
async fn standing(state: &AppState, project: &Project) -> (String, Vec<String>) {
    let root = Path::new(&project.root_path);
    let (mut told, branches) = match Facts::read(&state.store, project).await {
        Ok(facts) => (facts.told(root).await.unwrap_or_default(), facts.branches),
        Err(e) => (format!("Git cannot be read here: {e}"), Vec::new()),
    };
    let mut tasks = state
        .store
        .list_tasks(&project.id)
        .await
        .unwrap_or_default();
    tasks.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    for task in tasks.iter().take(LAST_TASKS) {
        told += &format!("\nA task of before: {} ({})", task.title, task.status);
    }
    (told, branches)
}
