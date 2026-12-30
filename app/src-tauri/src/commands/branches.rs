//! Commands for the branches of a project: which one a piece of work gets, and what the user does with it afterwards. Only
//! the window reaches them, and only a click merges, pushes or deletes. No session can.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use lodestone_domain::branches::{free_name, is_shared, name_from, name_problem};
use lodestone_domain::{
    BranchChoice, Fact, Finish, GitWords, Id, Project, ProjectBranch, PullState, Task, TaskStatus,
    Timestamp,
};
use lodestone_git::{Git, LocalBranch, PlanBranch, Standing, Vcs};
use lodestone_orchestrator::facts::{text_in, tool_for, Facts};
use lodestone_planner::run::Planner;
use lodestone_runner::ClaudeRunner;
use serde::Serialize;
use tauri::State;
use tokio::process::Command;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// How long `gh` and `glab` may take.
const TOOL_LIMIT: Duration = Duration::from_secs(60);

/// Most of a request that is told for a name.
const MAX_TOLD: usize = 2_000;

/// So many branches, the newest first, are asked for a merge that can be undone.
const MOST_UNDOABLE: usize = 50;

/// A branch that new work can go on in, or start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BranchOption {
    /// Its name.
    pub name: String,
    /// How many tasks have their work on it. None for a branch of the user.
    pub tasks: u32,
    /// Why no work can go on in it. It can still be a start.
    pub why_not: Option<String>,
    /// Only the remote has it. It comes to this computer when somebody chooses it.
    pub is_remote: bool,
}

/// Which branch a request would get.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BranchIdea {
    /// What Lodestone does by itself: the branch that is checked out, or a new one when none is.
    pub choice: BranchChoice,
    /// The new branch that it would make when the user wants one.
    pub new: BranchChoice,
    /// Every branch that is there, the one that changed last first.
    pub options: Vec<BranchOption>,
}

/// A task whose work is on a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BranchTask {
    /// The task.
    pub id: Id,
    /// Its key.
    pub key: String,
    /// Its title.
    pub title: String,
    /// How it is.
    pub status: TaskStatus,
}

/// A branch as the user sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BranchRow {
    /// Its name.
    pub name: String,
    /// The branch that it goes to.
    pub base: Option<String>,
    /// Lodestone made it, so it may delete it.
    pub is_ours: bool,
    /// The user has it checked out.
    pub is_current: bool,
    /// The team shares it, such as `main`.
    pub is_shared: bool,
    /// When its last commit was made.
    pub changed_at: Timestamp,
    /// Commits that `base` does not have. `None` when nobody knows.
    pub ahead: Option<u32>,
    /// Commits of `base` that it does not have.
    pub behind: Option<u32>,
    /// It had work, and all of it is in `base`.
    pub is_merged: bool,
    /// The tasks whose work is on it, in order.
    pub tasks: Vec<BranchTask>,
    /// The address of its pull request.
    pub pr_url: Option<String>,
    /// How that was when Lodestone looked last.
    pub pr_state: Option<PullState>,
    /// Commits that the remote does not have. `None` when it was never pushed, or there is no remote.
    pub unpushed: Option<u32>,
    /// Commits of the remote that are not on this computer.
    pub incoming: Option<u32>,
    /// The last merge into it, while it can be undone.
    pub undoable_merge: Option<String>,
    /// Only the remote has it.
    pub is_remote: bool,
}

/// What a pull request would say, and where it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PullDraft {
    /// Its title.
    pub title: String,
    /// Its text, as Markdown.
    pub text: String,
    /// The remote, by its name and address. `None` when there is none, or no telling which.
    pub remote: Option<String>,
    /// The program of the user that makes it. `None` when Lodestone knows none for this address.
    pub tool: Option<String>,
}

/// What came of a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Pulled {
    /// Its address.
    pub url: Option<String>,
    /// The branch was pushed, but this kept the request from being made.
    pub problem: Option<String>,
}

/// The branch of a piece of work that is about to be added.
#[derive(Debug)]
pub(super) struct Place {
    /// What was chosen.
    pub(super) choice: BranchChoice,
    /// The commit that it was made at just now.
    made_at: Option<(PlanBranch, String)>,
    /// The branch that the user's folder was on before.
    came_from: Option<String>,
}

pub(super) fn invalid(why: impl Into<String>) -> AppError {
    AppError::new("invalid", why)
}

pub(super) fn named(name: &str) -> AppResult<PlanBranch> {
    let fine = PlanBranch::new(name.trim());
    fine.ok_or_else(|| invalid(name_problem(name.trim()).unwrap_or_default()))
}

/// The tasks of each branch of a project, in order.
async fn tasks_by_branch(
    state: &AppState,
    project_id: &str,
) -> AppResult<HashMap<String, Vec<Task>>> {
    let mut by_branch: HashMap<String, Vec<Task>> = HashMap::new();
    let milestones = state.store.list_milestones(project_id).await?;
    let names: HashMap<&str, &str> = milestones
        .iter()
        .map(|m| (m.id.as_str(), m.branch.as_str()))
        .collect();
    for task in state.store.list_tasks(project_id).await? {
        let name = task.milestone_id.as_deref().and_then(|id| names.get(id));
        // One that has not begun is on no branch yet.
        let name = name.copied().unwrap_or_default();
        by_branch.entry(name.to_owned()).or_default().push(task);
    }
    Ok(by_branch)
}

/// Which branch a request would get, and which others are there.
#[tauri::command]
pub async fn branch_suggest(
    state: State<'_, AppState>,
    project_id: String,
    request: String,
) -> AppResult<BranchIdea> {
    let project = state.store.get_project(&project_id).await?;
    suggest(&state, &project, &request, None).await
}

async fn suggest(
    state: &AppState,
    project: &Project,
    request: &str,
    name: Option<&str>,
) -> AppResult<BranchIdea> {
    let root = Path::new(&project.root_path);
    let all = Git.branches(root).await?;
    let tasks = tasks_by_branch(state, &project.id).await?;
    let facts = Facts::read(&state.store, project).await?;
    let is_there = |b: &Fact<String>| facts.branches.contains(&b.value);
    let base = match facts.base() {
        Some(base) if is_there(&base) => base.value,
        Some(base) => {
            return Err(invalid(format!(
            "New branches start from {} by {}, but there is no such branch. Change it in Settings.",
            base.value, base.why
        )))
        }
        None => {
            return Err(invalid(
                "Lodestone cannot see which branch to start from. Choose one in Settings.",
            ))
        }
    };
    let finish = facts
        .finish(root, None, facts.target_of("").as_ref())
        .await?
        .value;
    let numbers = tasks.values().flatten();
    let numbers = numbers.filter_map(|t| t.key.rsplit('-').next()?.parse::<u64>().ok());
    let key = format!("{}-{}", project.key_prefix, numbers.max().unwrap_or(0) + 1);
    // One that is deleted keeps its name: its tasks still say it.
    let is_taken = |name: &str| {
        let below = format!("{name}/");
        tasks.contains_key(name)
            || all
                .iter()
                .any(|b| b.name == name || b.name.starts_with(&below))
    };
    let first = name.map_or_else(
        || name_from(&facts.pattern().value, request, &key),
        str::to_owned,
    );
    let options = all.iter().map(|b| BranchOption {
        name: b.name.clone(),
        tasks: tasks
            .get(&b.name)
            .map_or(0, |t| u32::try_from(t.len()).unwrap_or(u32::MAX)),
        why_not: why_not(&b.name),
        is_remote: false,
    });
    let there = facts.branches.iter();
    let there = there.filter(|name| !all.iter().any(|b| b.name == **name));
    let options = options.chain(there.map(|name| BranchOption {
        name: name.clone(),
        tasks: 0,
        why_not: why_not(name),
        is_remote: true,
    }));
    let new = BranchChoice {
        name: free_name(&first, is_taken),
        base,
        finish,
        is_new: true,
    };
    let here = all.iter().find(|b| b.is_current);
    Ok(BranchIdea {
        choice: here.map_or_else(|| new.clone(), |b| here_on(&b.name)),
        new,
        options: options.collect(),
    })
}

/// Why no task can work on a branch.
fn why_not(name: &str) -> Option<String> {
    PlanBranch::new(name)
        .is_none()
        .then(|| "unusual name".into())
}

/// Brings a branch that only the remote has to this computer. Does nothing when it is there, or nowhere.
async fn have(root: &Path, name: &PlanBranch) -> AppResult<()> {
    if let Some((remote, _)) = Git.remote(root).await? {
        Git.have_branch(root, &remote, name).await?;
    }
    Ok(())
}

/// Lets Claude Code name the branch of a request by the rules of the user.
#[tauri::command]
pub async fn branch_name(
    state: State<'_, AppState>,
    project_id: String,
    request: String,
) -> AppResult<String> {
    let project = state.store.get_project(&project_id).await?;
    let told: String = request.chars().take(MAX_TOLD).collect();
    let words = words(&state, &project, "the name of a branch", &told).await?;
    let name = words.title.trim().trim_matches('`').to_owned();
    named(&name)?;
    Ok(suggest(&state, &project, &request, Some(&name))
        .await?
        .new
        .name)
}

pub(super) async fn words(
    state: &AppState,
    project: &Project,
    what: &str,
    work: &str,
) -> AppResult<GitWords> {
    let planner = planner(state).await?;
    Ok(planner.git_words(project, what, work, |_| {}).await?)
}

/// What asks the user's own Claude Code.
pub(super) async fn planner(state: &AppState) -> AppResult<Planner<ClaudeRunner>> {
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;
    let runner = ClaudeRunner::new(&claude);
    Ok(Planner::new(runner, state.store.clone(), state.data_dir()))
}

/// Makes the user's folder ready for new work, which comes there when it is finished: the branch that is checked out, or the
/// chosen one, which is checked out then. `None` when the project cannot be read with git. Then the work itself says why.
pub(super) async fn prepare(
    state: &AppState,
    project: &Project,
    chosen: Option<BranchChoice>,
) -> AppResult<Option<Place>> {
    let root = Path::new(&project.root_path);
    let folder = match Git.folder(root).await {
        Ok(folder) => folder,
        Err(_) if chosen.is_none() => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if let Some(what) = folder.middle {
        return Err(invalid(format!(
            "Your folder is in the middle of {what}. End it there first."
        )));
    }
    let here = folder.branch.as_deref();
    let choice = match (chosen, here) {
        (Some(choice), _) => choice,
        (None, Some(here)) => here_on(here),
        (None, None) => {
            let why = "No branch is checked out in your folder. Choose one, or a new one.";
            return Err(invalid(why));
        }
    };
    if !choice.is_new && here == Some(choice.name.as_str()) {
        return Ok(Some(Place {
            choice,
            made_at: None,
            came_from: None,
        }));
    }
    require_no_work(state, project, here).await?;
    require_trust(project)?;
    let (name, base) = (named(&choice.name)?, named(&choice.base)?);
    if choice.is_new {
        require_own_name(&name)?;
    }
    let choice = BranchChoice {
        name: name.name().to_owned(),
        base: base.name().to_owned(),
        ..choice
    };
    have(root, if choice.is_new { &base } else { &name }).await?;
    Git.switch(root, &name, choice.is_new.then_some(&base))
        .await?;
    let made_at = match choice.is_new {
        true => Some((name, Git.head(root).await?)),
        false => None,
    };
    Ok(Some(Place {
        choice,
        made_at,
        came_from: here.map(str::to_owned),
    }))
}

/// Refuses to make a branch with a name that teams share, such as `develop`.
pub(super) fn require_own_name(name: &PlanBranch) -> AppResult<()> {
    match is_shared(name.name()) {
        true => Err(invalid(format!(
            "{} is a name for a branch that a team shares. Choose another name.",
            name.name()
        ))),
        false => Ok(()),
    }
}

/// Work in the user's folder as it is.
fn here_on(here: &str) -> BranchChoice {
    BranchChoice {
        name: here.to_owned(),
        base: here.to_owned(),
        finish: Finish::Keep,
        is_new: false,
    }
}

/// Refuses to switch the folder while tasks work for the branch that is there: their work comes into it.
async fn require_no_work(state: &AppState, project: &Project, here: Option<&str>) -> AppResult<()> {
    let tasks = tasks_by_branch(state, &project.id).await?;
    let own = here.and_then(|h| tasks.get(h));
    match own.and_then(|all| all.iter().find(|t| t.status.is_active())) {
        Some(task) => Err(invalid(format!(
            "{} still works for {}, and its work comes into your folder there. Switch when it is over.",
            task.key,
            here.unwrap_or_default()
        ))),
        None => Ok(()),
    }
}

/// Takes a branch away again whose work could not be added.
pub(super) async fn undo(state: &AppState, project: &Project, place: Option<Place>) {
    let Some(place) = place else {
        return;
    };
    if let Some(before) = place.came_from.as_deref().and_then(PlanBranch::new) {
        let root = Path::new(&project.root_path);
        if let Err(e) = Git.switch(root, &before, None).await {
            tracing::warn!(error = %e, "the folder stays on another branch");
            return;
        }
    }
    let Some((branch, tip)) = place.made_at else {
        return;
    };
    let gone = Git
        .unmake_branch(Path::new(&project.root_path), &branch, &tip)
        .await;
    if let Err(e) = gone {
        tracing::warn!(error = %e, "a new branch stays behind");
        return;
    }
    if let Err(e) = state.store.forget_branch(&project.id, branch.name()).await {
        tracing::warn!(error = %e, "a branch that is gone is still known");
    }
}

/// Makes the folders of several projects ready for work on a branch with the same name: it goes on where that is there, and
/// begins where it is not. All of them or none. With `along`, a new one begins right where the folder is.
pub(super) async fn prepare_all(
    state: &AppState,
    projects: Vec<Project>,
    name: &str,
    along: bool,
) -> AppResult<Vec<(Project, Option<Place>)>> {
    let mut ready = Vec::new();
    for project in projects {
        let place = match choice_in(state, &project, name, along).await {
            Ok(choice) => prepare(state, &project, Some(choice)).await,
            Err(e) => Err(e),
        };
        match place {
            Ok(place) => ready.push((project, place)),
            Err(mut e) => {
                undo_all(state, ready).await;
                e.message = format!("{}: {}", project.name, e.message);
                return Err(e);
            }
        }
    }
    Ok(ready)
}

pub(super) async fn undo_all(state: &AppState, places: Vec<(Project, Option<Place>)>) {
    for (project, place) in places.into_iter().rev() {
        undo(state, &project, place).await;
    }
}

async fn choice_in(
    state: &AppState,
    project: &Project,
    name: &str,
    along: bool,
) -> AppResult<BranchChoice> {
    let root = Path::new(&project.root_path);
    let name = named(name)?;
    let all = Git.branches(root).await?;
    let there = match Git.remote(root).await? {
        Some((remote, _)) => Git.remote_branches(root, &remote).await?,
        None => Vec::new(),
    };
    // One that only the remote has is that one, and not a new one with the same name.
    if all.iter().any(|b| b.name == name.name()) || there.iter().any(|b| b == name.name()) {
        return Ok(here_on(name.name()));
    }
    let idea = suggest(state, project, "", None).await;
    if !along {
        let new = idea?.new;
        return Ok(BranchChoice {
            name: name.name().to_owned(),
            ..new
        });
    }
    let here = all
        .iter()
        .find(|b| b.is_current)
        .ok_or_else(|| invalid("No branch is checked out in your folder. Switch to one first."))?;
    Ok(BranchChoice {
        name: name.name().to_owned(),
        base: here.name.clone(),
        finish: idea.map_or(Finish::Keep, |i| i.new.finish),
        is_new: true,
    })
}

/// Switches the folders of these projects to a branch, which is made where it is not there. What is not committed comes along,
/// and Lodestone's work with it. All of them or none: git refuses when something would be lost.
#[tauri::command]
pub async fn branch_move(
    state: State<'_, AppState>,
    project_ids: Vec<Id>,
    name: String,
) -> AppResult<()> {
    let mut projects = Vec::new();
    for id in &project_ids {
        projects.push(state.store.get_project(id).await?);
    }
    let places = prepare_all(&state, projects, &name, true).await?;
    for (project, place) in places {
        note(&state, &project.id, place.as_ref()).await?;
        let from = place.as_ref().and_then(|p| p.came_from.as_deref());
        state.work.follow_folder(&project.id, from).await?;
    }
    Ok(())
}

/// Keeps whose branch it is that gets the work: only what Lodestone made may it delete.
pub(super) async fn note(
    state: &AppState,
    project_id: &str,
    place: Option<&Place>,
) -> AppResult<()> {
    if let Some(place) = place {
        state.store.note_branch(project_id, &place.choice).await?;
    }
    Ok(())
}

/// The branches of a project, those with work of Lodestone first.
#[tauri::command]
pub async fn branch_list(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<BranchRow>> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let all = Git.branches(root).await?;
    let known = state.store.known_branches(&project_id).await?;
    let mut tasks = tasks_by_branch(&state, &project_id).await?;
    let facts = Facts::read(&state.store, &project).await?;
    let mut rows = Vec::with_capacity(all.len());
    for branch in &all {
        let about = known.iter().find(|k| k.name == branch.name);
        let own = tasks.remove(&branch.name).unwrap_or_default();
        rows.push(row(root, &facts, branch, about, own).await);
    }
    if let Some(remote) = facts.remote.as_deref() {
        let there = Git.branches_of(root, remote).await?;
        for (row, own) in rows.iter_mut().zip(&all) {
            let Some(other) = there.iter().find(|b| b.name == own.name) else {
                continue;
            };
            let (unpushed, incoming) = match other.tip == own.tip {
                true => (0, 0),
                false => (
                    Git.count(root, &own.tip, &[&other.tip]).await?,
                    Git.count(root, &other.tip, &[&own.tip]).await?,
                ),
            };
            (row.unpushed, row.incoming) = (Some(unpushed), Some(incoming));
        }
        for other in there {
            if !all.iter().any(|b| b.name == other.name) {
                let shared = facts.is_shared(&other.name);
                rows.push(only_there(other, shared));
            }
        }
    }
    // A merge changes when a branch changed last, so an older one has none that is new.
    for row in rows.iter_mut().filter(|r| !r.is_remote).take(MOST_UNDOABLE) {
        if let Some(name) = PlanBranch::new(&row.name) {
            row.undoable_merge = Git.undoable_merge(root, &name).await?;
        }
    }
    rows.sort_by_key(|r| (r.is_remote, r.tasks.is_empty() && !r.is_ours));
    Ok(rows)
}

/// A branch that only the remote has.
fn only_there(branch: LocalBranch, is_shared: bool) -> BranchRow {
    BranchRow {
        name: branch.name,
        base: None,
        is_ours: false,
        is_current: false,
        is_shared,
        changed_at: branch.changed_at,
        ahead: None,
        behind: None,
        is_merged: false,
        tasks: Vec::new(),
        pr_url: None,
        pr_state: None,
        unpushed: None,
        incoming: None,
        undoable_merge: None,
        is_remote: true,
    }
}

/// Asks the remote what is new. Nothing of the user's own changes.
#[tauri::command]
pub async fn branch_news(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    require_trust(&project)?;
    let root = Path::new(&project.root_path);
    let Some((remote, _)) = Git.remote(root).await? else {
        return Err(invalid("This project has no remote to ask."));
    };
    Ok(Git.fetch(root, &remote).await?)
}

/// Gives a branch another name on this computer.
#[tauri::command]
pub async fn branch_rename(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    to: String,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let (branch, to) = (named(&name)?, named(&to)?);
    require_own_name(&to)?;
    let facts = Facts::read(&state.store, &project).await?;
    if facts.is_shared(branch.name()) {
        return Err(invalid(format!(
            "Your team shares {name}, so it keeps its name."
        )));
    }
    // Tasks and requests say the name of their branch.
    let own = tasks_by_branch(&state, &project_id).await?.remove(&name);
    if own.is_some_and(|tasks| !tasks.is_empty()) {
        return Err(invalid(format!(
            "Tasks have their work on {name}, so it keeps its name."
        )));
    }
    let root = Path::new(&project.root_path);
    Git.rename_branch(root, &branch, &to).await?;
    let known = state.store.known_branches(&project_id).await?;
    if let Some(about) = known.into_iter().find(|k| k.name == name && !k.is_users) {
        let choice = BranchChoice {
            name: to.name().to_owned(),
            base: about.base,
            finish: about.finish,
            is_new: true,
        };
        state.store.note_branch(&project_id, &choice).await?;
    }
    Ok(())
}

async fn row(
    root: &Path,
    facts: &Facts,
    branch: &LocalBranch,
    about: Option<&ProjectBranch>,
    tasks: Vec<Task>,
) -> BranchRow {
    let has_work = about.is_some() || !tasks.is_empty();
    // Where a new branch started is where its work goes, unless the user said something else.
    let began = about.filter(|a| !a.is_users).map(|a| a.base.clone());
    let base = facts.chosen_for(&branch.name).or(began);
    let base = base.or_else(|| facts.target_of(&branch.name).map(|t| t.value));
    let base = base.filter(|b| *b != branch.name && has_work);
    let base = base.as_deref();
    let standing = match (
        PlanBranch::new(&branch.name),
        base.and_then(PlanBranch::new),
    ) {
        (Some(name), Some(to)) => Git.standing(root, &name, &to).await.ok(),
        _ => None,
    };
    let pr_state = about.and_then(|a| a.pr_state);
    let was_done = tasks
        .iter()
        .any(|t| t.status == TaskStatus::Done && t.commit_sha.is_some());
    let is_in = matches!(standing, Some(Standing { ahead: 0, .. }));
    BranchRow {
        name: branch.name.clone(),
        base: base.map(str::to_owned),
        is_ours: about.map_or(!tasks.is_empty(), |a| !a.is_users) && !facts.is_shared(&branch.name),
        is_current: branch.is_current,
        is_shared: facts.is_shared(&branch.name),
        changed_at: branch.changed_at,
        ahead: standing.map(|s| s.ahead),
        behind: standing.map(|s| s.behind),
        is_merged: (was_done && is_in) || pr_state == Some(PullState::Merged),
        tasks: tasks
            .into_iter()
            .map(|t| BranchTask {
                id: t.id,
                key: t.key,
                title: t.title,
                status: t.status,
            })
            .collect(),
        pr_url: about.and_then(|a| a.pr_url.clone()),
        pr_state,
        unpushed: None,
        incoming: None,
        undoable_merge: None,
        is_remote: false,
    }
}

/// Makes a branch for later work. The folder of the user stays where it is.
#[tauri::command]
pub async fn branch_create(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    base: String,
    finish: Finish,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let (branch, start) = (named(&name)?, named(&base)?);
    require_own_name(&branch)?;
    let choice = BranchChoice {
        name: branch.name().to_owned(),
        base: start.name().to_owned(),
        finish,
        is_new: true,
    };
    let root = Path::new(&project.root_path);
    have(root, &start).await?;
    let tip = Git.make_branch(root, &branch, &start).await?;
    if let Err(e) = state.store.note_branch(&project_id, &choice).await {
        let place = Place {
            choice,
            made_at: Some((branch, tip)),
            came_from: None,
        };
        undo(&state, &project, Some(place)).await;
        return Err(e.into());
    }
    Ok(())
}

/// Refuses while Claude Code works on a task of the branch.
pub(super) async fn require_quiet(
    state: &AppState,
    project_id: &str,
    name: &str,
) -> AppResult<Vec<Task>> {
    let mut tasks = tasks_by_branch(state, project_id).await?;
    let own = tasks.remove(name).unwrap_or_default();
    let is_busy = |t: &&Task| {
        matches!(
            t.status,
            TaskStatus::InProgress | TaskStatus::Verifying | TaskStatus::WithYou
        )
    };
    match own.iter().find(is_busy) {
        Some(task) => Err(invalid(format!(
            "{} is still being worked on in {name}. Wait until it is done.",
            task.key
        ))),
        None => Ok(own),
    }
}

/// Refuses for a project that the user does not trust yet: its own hooks may run.
pub(super) fn require_trust(project: &Project) -> AppResult<()> {
    match project.trusted_at {
        Some(_) => Ok(()),
        None => Err(invalid(
            "Lodestone needs your trust in this project first: its own git hooks may run.",
        )),
    }
}

/// An address without the name and password that can stand in it.
fn plain_address(address: &str) -> String {
    match address.split_once("://") {
        Some((kind, rest)) => {
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            let host = host.rsplit('@').next().unwrap_or_default();
            format!("{kind}://{host}/{path}")
        }
        None => address.to_owned(),
    }
}

/// The text that pull requests of a project begin with, by a file of the team.
async fn template(state: &AppState, project: &Project) -> Option<String> {
    let root = Path::new(&project.root_path);
    let facts = Facts::read(&state.store, project).await.ok()?;
    let file = facts.all(root).await.ok()?.template?;
    text_in(root, &file)
}

/// What a pull request would say, from the commits and tasks, without tokens.
#[tauri::command]
pub async fn branch_pull_draft(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    into: String,
) -> AppResult<PullDraft> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let (branch, base) = (named(&name)?, named(&into)?);
    let subjects = Git.subjects(root, &branch, &base).await?;
    let subjects: Vec<&str> = subjects
        .iter()
        .map(|s| s.strip_prefix("[lodestone] ").unwrap_or(s))
        .collect();
    let mut tasks = tasks_by_branch(&state, &project_id).await?;
    let summaries = tasks.remove(&name).unwrap_or_default();
    let summaries = summaries.iter().filter(|t| t.status == TaskStatus::Done);
    let summaries: Vec<&str> = summaries.filter_map(|t| t.summary.as_deref()).collect();
    let title = match subjects.as_slice() {
        [only] => (*only).to_owned(),
        _ => name
            .rsplit('/')
            .next()
            .unwrap_or(&name)
            .replace(['-', '_'], " "),
    };
    let text = match (subjects.as_slice(), summaries.as_slice()) {
        ([_], [summary]) => (*summary).to_owned(),
        (all, _) => all
            .iter()
            .map(|s| format!("- {s}"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let text = match template(state.inner(), &project).await {
        Some(template) => format!("{text}\n\n{template}").trim().to_owned(),
        None => text,
    };
    let remote = Git.remote(root).await?;
    Ok(PullDraft {
        title,
        text,
        tool: remote
            .as_ref()
            .and_then(|(_, a)| tool_for(a))
            .map(str::to_owned),
        remote: remote.map(|(name, address)| format!("{name} ({})", plain_address(&address))),
    })
}

/// Lets Claude Code write the words of a pull request by the rules of the user.
#[tauri::command]
pub async fn branch_pull_words(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    into: String,
) -> AppResult<GitWords> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let subjects = Git.subjects(root, &named(&name)?, &named(&into)?).await?;
    let mut tasks = tasks_by_branch(&state, &project_id).await?;
    let tasks = tasks.remove(&name).unwrap_or_default();
    let done = tasks.iter().filter(|t| t.status == TaskStatus::Done);
    let done = done.map(|t| {
        format!(
            "Task: {}\n{}",
            t.title,
            t.summary.as_deref().unwrap_or_default()
        )
    });
    let work = format!(
        "Branch {name}, to be merged into {into}.\n\nCommits:\n{}\n\n{}",
        subjects.join("\n"),
        done.collect::<Vec<_>>().join("\n\n")
    );
    let work: String = work.chars().take(10 * MAX_TOLD).collect();
    let work = match template(state.inner(), &project).await {
        Some(template) => {
            format!("{work}\n\nThe text fills in this template of the team:\n{template}")
        }
        None => work,
    };
    let what = "the title and the text of a pull request";
    words(&state, &project, what, &work).await
}

/// Pushes a branch and asks for a pull request with the user's own `gh` or `glab`. One that has an open request already is
/// only pushed.
#[tauri::command]
pub async fn branch_pull(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    into: String,
    title: String,
    text: String,
) -> AppResult<Pulled> {
    let words = GitWords { title, text };
    pull(&state, &project_id, &name, &into, &words, None).await
}

/// [`branch_pull`] with another program instead of the one that fits the address, for tests.
pub async fn pull(
    state: &AppState,
    project_id: &str,
    name: &str,
    into: &str,
    words: &GitWords,
    program: Option<&str>,
) -> AppResult<Pulled> {
    let project = state.store.get_project(project_id).await?;
    let root = Path::new(&project.root_path);
    let (branch, base) = (named(name)?, named(into)?);
    if Facts::read(&state.store, &project).await?.is_shared(name) || branch == base {
        return Err(invalid(format!(
            "{name} is not pushed from here. Choose a branch with work of its own."
        )));
    }
    if words.title.trim().is_empty() {
        return Err(invalid("A pull request needs a title."));
    }
    require_quiet(state, project_id, name).await?;
    require_trust(&project)?;
    let Some((remote, address)) = Git.remote(root).await? else {
        return Err(invalid(
            "This project has no remote to push to, or several without one named origin. Add one with git remote add origin.",
        ));
    };
    let known = state.store.known_branches(project_id).await?;
    let known = known.into_iter().find(|b| b.name == name);
    Git.push(root, &remote, &branch).await?;
    if let Some(ProjectBranch {
        pr_url: Some(url),
        pr_state: Some(PullState::Open),
        ..
    }) = &known
    {
        return Ok(Pulled {
            url: Some(url.clone()),
            problem: None,
        });
    }
    let Some(program) = program.or_else(|| tool_for(&address)) else {
        return Ok(Pulled {
            url: None,
            problem: Some("Lodestone knows no program that makes a pull request at this address. Make it on the website.".into()),
        });
    };
    let is_glab = program.ends_with("glab");
    let args = match is_glab {
        true => vec![
            "mr".into(),
            "create".into(),
            "--yes".into(),
            format!("--source-branch={name}"),
            format!("--target-branch={into}"),
            format!("--title={}", words.title.trim()),
            format!("--description={}", words.text),
        ],
        false => vec![
            "pr".into(),
            "create".into(),
            format!("--head={name}"),
            format!("--base={into}"),
            format!("--title={}", words.title.trim()),
            format!("--body={}", words.text),
        ],
    };
    let said = match tool(root, program, &args).await {
        Ok(said) => said,
        Err(problem) => {
            return Ok(Pulled {
                url: None,
                problem: Some(problem),
            })
        }
    };
    let url = said.split_whitespace().rfind(|w| w.starts_with("https://"));
    let Some(url) = url.map(str::to_owned) else {
        return Ok(Pulled {
            url: None,
            problem: Some(format!("{program} did not say where the pull request is.")),
        });
    };
    if known.is_none() {
        // A branch of the user, or one from before Lodestone noted them.
        let choice = BranchChoice {
            name: name.to_owned(),
            base: into.to_owned(),
            finish: Finish::PullRequest,
            is_new: false,
        };
        state.store.note_branch(project_id, &choice).await?;
    }
    let open = PullState::Open;
    state
        .store
        .note_pull_request(project_id, name, &url, open)
        .await?;
    Ok(Pulled {
        url: Some(url),
        problem: None,
    })
}

/// Runs `gh` or `glab` in the project. Gives what it wrote, or in words why it did not work.
async fn tool(root: &Path, program: &str, args: &[String]) -> Result<String, String> {
    let mut command = Command::new(program);
    lodestone_env::as_the_user_has_it(command.as_std_mut());
    command
        .args(args)
        .current_dir(root)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_PROMPT", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let done = tokio::time::timeout(TOOL_LIMIT, command.output()).await;
    let output = match done {
        Err(_) => return Err(format!("{program} did not answer in a minute.")),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("{program} is not installed. Install it and sign in, or make the pull request on the website."))
        }
        Ok(Err(e)) => return Err(format!("{program} could not be started: {e}")),
        Ok(Ok(output)) => output,
    };
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(format!("{program} said: {}", said.trim()))
}

/// Looks up how the pull request of a branch is now.
#[tauri::command]
pub async fn branch_pull_check(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> AppResult<PullState> {
    let project = state.store.get_project(&project_id).await?;
    let known = state.store.known_branches(&project_id).await?;
    let url = known
        .into_iter()
        .find(|b| b.name == name)
        .and_then(|b| b.pr_url);
    let url = url.ok_or_else(|| invalid("This branch has no pull request."))?;
    let program = tool_for(&url).unwrap_or("gh");
    let args: &[&str] = match program {
        "glab" => &["mr", "view", &name, "--output=json"],
        _ => &["pr", "view", &url, "--json=state"],
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let said = tool(Path::new(&project.root_path), program, &args).await;
    let said = said.map_err(|why| AppError::new("tool", why))?;
    let found = read_state(&said);
    let found = found.ok_or_else(|| {
        AppError::new(
            "tool",
            format!("{program} did not say how the pull request is."),
        )
    })?;
    state
        .store
        .note_pull_request(&project_id, &name, &url, found)
        .await?;
    Ok(found)
}

/// Reads what `gh` or `glab` say in JSON.
fn read_state(said: &str) -> Option<PullState> {
    let json: serde_json::Value = serde_json::from_str(said).ok()?;
    match json.get("state")?.as_str()?.to_ascii_lowercase().as_str() {
        "open" | "opened" => Some(PullState::Open),
        "merged" => Some(PullState::Merged),
        "closed" | "locked" => Some(PullState::Closed),
        _ => None,
    }
}

/// Deletes a branch that Lodestone made. Its commits stay in the repository under another name.
#[tauri::command]
pub async fn branch_delete(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let known = state.store.known_branches(&project_id).await?;
    let known = known.into_iter().find(|b| b.name == name);
    let tasks = require_quiet(&state, &project_id, &name).await?;
    let is_ours = known.as_ref().map_or(!tasks.is_empty(), |b| !b.is_users);
    if !is_ours || is_shared(&name) {
        return Err(invalid(format!(
            "Lodestone did not make {name}, so it does not delete it."
        )));
    }
    let is_over = |t: &&Task| matches!(t.status, TaskStatus::Done | TaskStatus::Skipped);
    if let Some(task) = tasks.iter().find(|t| !is_over(t)) {
        return Err(invalid(format!(
            "{} is not over and needs this branch. Finish or skip it first.",
            task.key
        )));
    }
    Git.delete_branch(Path::new(&project.root_path), &named(&name)?)
        .await?;
    state.store.forget_branch(&project_id, &name).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_follows_the_address() {
        for (address, tool) in [
            ("https://github.com/acme/billing-api.git", Some("gh")),
            ("git@github.com:acme/billing-api.git", Some("gh")),
            ("ssh://git@gitlab.acme.example:22/acme/x.git", Some("glab")),
            ("https://git.acme.example/github/x.git", None),
            ("/srv/github/x.git", None),
            ("../gitlab.git", None),
        ] {
            assert_eq!(tool_for(address), tool, "{address}");
        }
        let plain = plain_address("https://dev:invented@github.com/acme/x.git");
        assert_eq!(plain, "https://github.com/acme/x.git");
    }

    #[test]
    fn the_state_of_a_request_is_read() {
        assert_eq!(read_state(r#"{"state":"MERGED"}"#), Some(PullState::Merged));
        assert_eq!(
            read_state(r#"{"state":"opened","x":1}"#),
            Some(PullState::Open)
        );
        assert_eq!(read_state("nothing"), None);
    }
}
