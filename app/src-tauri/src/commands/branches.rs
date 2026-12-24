//! Commands for the branches of a project: which one a piece of work gets, and what the user does with it afterwards. Only
//! the window reaches them, and only a click merges, pushes or deletes. No session can.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use lodestone_domain::branches::{free_name, is_shared, name_from, name_problem};
use lodestone_domain::{
    BranchChoice, Finish, GitWords, Id, Project, ProjectBranch, PullState, Task, TaskStatus,
    Timestamp,
};
use lodestone_git::{Git, LocalBranch, PlanBranch, Standing, Vcs};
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

/// A branch that new work can go on in, or start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BranchOption {
    /// Its name.
    pub name: String,
    /// How many tasks have their work on it. None for a branch of the user.
    pub tasks: u32,
    /// Why no work can go on in it. It can still be a start.
    pub why_not: Option<String>,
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
    /// What the user wants when the work is over.
    pub finish: Finish,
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
        let name = name.copied().unwrap_or(lodestone_store::TASKS_BRANCH);
        by_branch.entry(name.to_owned()).or_default().push(task);
    }
    Ok(by_branch)
}

/// The branch that new work starts from when the user says nothing.
pub(super) fn usual_base(project: &Project, all: &[LocalBranch]) -> AppResult<String> {
    let is_there = |name: &str| all.iter().any(|b| b.name == name);
    if let Some(base) = &project.settings.branches.base {
        return match is_there(base) {
            true => Ok(base.clone()),
            false => Err(invalid(format!(
                "The settings say that new branches start from {base}, but there is no such branch. Change it in Settings."
            ))),
        };
    }
    let current = all.iter().find(|b| b.is_current).map(|b| b.name.clone());
    let usual = ["main", "master", "develop"]
        .into_iter()
        .find(|n| is_there(n));
    let base = current.or(usual.map(str::to_owned));
    base.ok_or_else(|| {
        invalid("Lodestone cannot see which branch to start from. Choose one in Settings.")
    })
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
    let all = Git.branches(Path::new(&project.root_path)).await?;
    let tasks = tasks_by_branch(state, &project.id).await?;
    let settings = &project.settings.branches;
    let base = usual_base(project, &all)?;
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
        || name_from(&settings.pattern, request, &key),
        str::to_owned,
    );
    let options = all.iter().map(|b| BranchOption {
        name: b.name.clone(),
        tasks: tasks
            .get(&b.name)
            .map_or(0, |t| u32::try_from(t.len()).unwrap_or(u32::MAX)),
        why_not: why_not(b),
    });
    let new = BranchChoice {
        name: free_name(&first, is_taken),
        base,
        finish: settings.finish,
        is_new: true,
    };
    let here = all.iter().find(|b| b.is_current);
    Ok(BranchIdea {
        choice: here.map_or_else(|| new.clone(), |b| here_on(project, &b.name)),
        new,
        options: options.collect(),
    })
}

/// Why no task can work on a branch.
fn why_not(branch: &LocalBranch) -> Option<String> {
    PlanBranch::new(&branch.name)
        .is_none()
        .then(|| "unusual name".into())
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
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;
    let planner = Planner::new(
        ClaudeRunner::new(&claude),
        state.store.clone(),
        state.data_dir(),
    );
    Ok(planner.git_words(project, what, work, |_| {}).await?)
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
        (None, Some(here)) => here_on(project, here),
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
fn require_own_name(name: &PlanBranch) -> AppResult<()> {
    match is_shared(name.name()) {
        true => Err(invalid(format!(
            "{} is a name for a branch that a team shares. Choose another name.",
            name.name()
        ))),
        false => Ok(()),
    }
}

/// Work in the user's folder as it is.
fn here_on(project: &Project, here: &str) -> BranchChoice {
    BranchChoice {
        name: here.to_owned(),
        base: here.to_owned(),
        finish: project.settings.branches.finish,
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
    let usual = usual_base(&project, &all).ok();
    let mut rows = Vec::with_capacity(all.len());
    for branch in &all {
        let about = known.iter().find(|k| k.name == branch.name);
        let own = tasks.remove(&branch.name).unwrap_or_default();
        rows.push(row(root, &project, branch, about, own, usual.as_deref()).await);
    }
    rows.sort_by_key(|r| r.tasks.is_empty() && !r.is_ours);
    Ok(rows)
}

async fn row(
    root: &Path,
    project: &Project,
    branch: &LocalBranch,
    about: Option<&ProjectBranch>,
    tasks: Vec<Task>,
    usual: Option<&str>,
) -> BranchRow {
    let has_work = about.is_some() || !tasks.is_empty();
    let base = about.map(|a| a.base.as_str()).or(usual);
    let base = base.filter(|b| *b != branch.name && has_work);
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
        finish: about.map_or(project.settings.branches.finish, |a| a.finish),
        is_ours: about.map_or(!tasks.is_empty(), |a| !a.is_users) && !is_shared(&branch.name),
        is_current: branch.is_current,
        is_shared: is_shared(&branch.name),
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

/// Merges a branch into another one, in the user's own repository. Changes nothing when that is not possible.
#[tauri::command]
pub async fn branch_merge(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    into: String,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let (branch, base) = (named(&name)?, named(&into)?);
    if branch == base {
        return Err(invalid("A branch cannot be merged into itself."));
    }
    require_quiet(&state, &project_id, &name).await?;
    // The work of a task never moves while its branch does.
    require_quiet(&state, &project_id, &into).await?;
    let root = Path::new(&project.root_path);
    if let Some((remote, _)) = Git.remote(root).await? {
        Git.have_branch(root, &remote, &base).await?;
    }
    Git.merge_into(root, &branch, &base).await?;
    Ok(())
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

/// The program that makes a pull request at an address, by the name of its host.
pub(super) fn tool_for(address: &str) -> Option<&'static str> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or_default();
    // A path on this computer has no host.
    if host.is_empty() || !(address.contains("://") || host.contains(':')) {
        return None;
    }
    let host = host.to_ascii_lowercase();
    if host.contains("github") {
        Some("gh")
    } else if host.contains("gitlab") {
        Some("glab")
    } else {
        None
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
    if is_shared(branch.name()) || branch == base {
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
