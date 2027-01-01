//! Requests that are worked through step by step. One click starts every step that stays on this computer. A merge is made,
//! looked at and tested on no branch first. Commits, pushes and pull requests are only shown: the user clicks each of them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lodestone_context::secrets::mask;
use lodestone_domain::conflicts::MergeDraft;
use lodestone_domain::understand::{AskedPlace, Understood};
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::walk::{
    steps_of, FileSort, FitState, LinkedProject, StepKind, StepState, Unread, Verdict, Walk,
    WalkMerge, WalkState, WalkStep, WalkTalk,
};
use lodestone_domain::{BranchChoice, Id, Project, TaskStatus, TaskWay};
use lodestone_git::{Git, GitError, PlanBranch, Prepared, SharedFile, Source};
use lodestone_links::{compare_sides, is_of_use, is_settings, FileText, Sides};
use lodestone_orchestrator::commands::COMMAND_LIMIT;
use lodestone_orchestrator::facts::{without_secrets, Facts};
use lodestone_orchestrator::schedule::WorkEvent;
use lodestone_planner::run::PlanningEvent;
use lodestone_store::{now_ms, Store};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;
use tokio::sync::mpsc;

use super::approval::do_request;
use super::branches::{invalid, named, planner, require_own_name, require_quiet, require_trust};
use super::folder::beside_remote;
use super::merges::{keep_clash, newest, source, BESIDE_REMOTE};
use super::task::announce as announce_work;
use crate::active_runs::{Job, RunTicket};
use crate::error::{AppError, AppResult};
use crate::events::WalkChangedEvent;
use crate::state::AppState;

/// How often a task of a request is looked at, and whether the user stopped a request.
const LOOK_AGAIN: Duration = Duration::from_millis(400);
/// Most characters of a change that Claude Code is told. It reads the rest in the files.
const MAX_CHANGE: usize = 60_000;

/// A request with what to make of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, specta::Type)]
pub struct WalkView {
    /// The request.
    pub walk: Walk,
    /// What to make of its merge. `None` without one, and before something is known.
    pub verdict: Option<Verdict>,
    /// Why, the reasons one by one.
    pub why: Vec<String>,
}

impl From<Walk> for WalkView {
    fn from(walk: Walk) -> Self {
        let (verdict, why) = walk
            .verdict()
            .map_or((None, vec![]), |(v, why)| (Some(v), why));
        Self { walk, verdict, why }
    }
}

/// Who hears how a request goes on.
#[derive(Clone)]
pub struct Hears {
    /// Something of the request changed.
    pub walk: Arc<dyn Fn(&Walk) + Send + Sync>,
    /// Something happens in a task of it.
    pub work: Arc<dyn Fn(WorkEvent) + Send + Sync>,
}

/// Its id in [`crate::active_runs::ActiveRuns`].
fn run_id(id: &str) -> String {
    format!("walk-{id}")
}

/// A request as it is now. One that nobody works on any more was left behind when Lodestone was closed.
fn as_it_is(state: &AppState, mut walk: Walk) -> Walk {
    if walk.state == WalkState::Running && !state.runs.is_active(&run_id(&walk.id)) {
        walk.state = WalkState::Stopped;
    }
    walk
}

/// The requests of a project, the newest first.
#[tauri::command]
pub async fn walk_list(state: State<'_, AppState>, project_id: String) -> AppResult<Vec<WalkView>> {
    let walks = state.store.list_walks(&project_id).await?.into_iter();
    Ok(walks.map(|w| as_it_is(&state, w).into()).collect())
}

/// The requests of a whole workspace that are not over, the last touched first.
#[tauri::command]
pub async fn walk_open(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<WalkView>> {
    let mut open = Vec::new();
    for project in state.store.list_projects(&workspace_id).await? {
        let walks = state.store.list_walks(&project.id).await?.into_iter();
        let walks = walks.filter(|w| w.state != WalkState::Done);
        open.extend(walks.map(|w| as_it_is(&state, w)));
    }
    open.sort_by_key(|w| std::cmp::Reverse(w.updated_at));
    Ok(open.into_iter().map(WalkView::from).collect())
}

/// Most requests that are listed of a whole workspace.
const MOST: usize = 200;

/// The requests of a whole workspace, also those that are over, the last touched first.
#[tauri::command]
pub async fn walk_recent(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<WalkView>> {
    let mut all = Vec::new();
    for project in state.store.list_projects(&workspace_id).await? {
        all.extend(state.store.list_walks(&project.id).await?);
    }
    all.sort_by_key(|w| std::cmp::Reverse(w.updated_at));
    all.truncate(MOST);
    Ok(all
        .into_iter()
        .map(|w| as_it_is(&state, w).into())
        .collect())
}

/// Where a message stands: at the end of a talk, or as the beginning of another way. Without either it begins a new talk.
#[derive(Debug, Clone, Default, serde::Deserialize, specta::Type)]
pub struct TalkPlace {
    /// Any message of the talk that it goes on with.
    pub thread: Option<String>,
    /// The last message that belongs to both ways. What came after it stays in the other talk only.
    pub after: Option<String>,
}

/// Another message of the same project. Work of one project must never look like that of another.
async fn of_project(state: &AppState, walk: &Walk, id: &str) -> AppResult<Walk> {
    let other = state.store.get_walk(id).await?;
    match other.project_id == walk.project_id {
        true => Ok(other),
        false => Err(invalid("This talk belongs to another project.")),
    }
}

/// Puts a message where it belongs. One that was deleted meanwhile is refused, and nothing is kept.
async fn put(state: &AppState, walk: &mut Walk, place: &TalkPlace) -> AppResult<()> {
    (walk.thread, walk.after) = match (&place.thread, &place.after) {
        (Some(id), _) => {
            let other = of_project(state, walk, id).await?;
            let first = other.thread.unwrap_or(other.id);
            // Who writes in a talk wants to have it.
            state.store.bin_talk(&first, None).await?;
            (Some(first), None)
        }
        (None, Some(id)) => (None, Some(of_project(state, walk, id).await?.id)),
        (None, None) => (None, None),
    };
    Ok(())
}

/// Every message of the talk that this one belongs to, in its order, with what came before the talk took another way.
async fn whole_talk(state: &AppState, id: &str) -> AppResult<Vec<Walk>> {
    let walk = state.store.get_walk(id).await?;
    let first = walk.thread.unwrap_or(walk.id);
    let mut all = state.store.list_thread(&first).await?;
    // Every way began after an earlier one, so this ends.
    while let Some(after) = all.first().and_then(|w| w.after.clone()) {
        let Ok(last) = state.store.get_walk(&after).await else {
            // It was deleted. What is left can still be read.
            break;
        };
        let first = last.thread.unwrap_or(last.id);
        let mut before = state.store.list_thread(&first).await?;
        let end = before.iter().position(|w| w.id == after);
        before.truncate(end.map_or(0, |at| at + 1));
        if before.is_empty() {
            break;
        }
        before.append(&mut all);
        all = before;
    }
    Ok(all)
}

/// Every message of the talk that this one belongs to, in its order.
#[tauri::command]
pub async fn walk_thread(state: State<'_, AppState>, id: String) -> AppResult<Vec<WalkView>> {
    let all = whole_talk(&state, &id).await?.into_iter();
    Ok(all.map(|w| as_it_is(&state, w).into()).collect())
}

/// Begins a talk: a request without steps. Nothing of it changes a file. [`walk_ask`] gets the answer.
#[tauri::command]
pub async fn walk_talk(
    state: State<'_, AppState>,
    project_id: String,
    words: String,
    place: TalkPlace,
) -> AppResult<WalkView> {
    let mut walk = say(&state, &project_id, &words, Vec::new(), &place).await?;
    walk.state = WalkState::Done;
    state.store.keep_walk(&mut walk).await?;
    Ok(walk.into())
}

/// Keeps the plan of a request in its talk. The plan is written and approved as always, and this message is over after that.
/// A project has one plan at a time, so one that still waits is left out.
#[tauri::command]
pub async fn walk_plan(
    state: State<'_, AppState>,
    project_id: String,
    words: String,
    place: TalkPlace,
) -> AppResult<WalkView> {
    let steps = vec![WalkStep::new(StepKind::Plan, "")];
    let mut walk = say(&state, &project_id, &words, steps, &place).await?;
    end_plans(&state, &project_id, Some(&walk.id)).await?;
    walk.steps[0].state = StepState::NeedsYou;
    walk.steps[0].note = Some("Nothing starts before you approve it.".into());
    walk.state = WalkState::NeedsYou;
    state.store.keep_walk(&mut walk).await?;
    Ok(walk.into())
}

/// Ends the messages of a project that wait for its plan: it was approved, or the message `newer` has the plan now.
pub(super) async fn end_plans(
    state: &AppState,
    project_id: &str,
    newer: Option<&str>,
) -> AppResult<()> {
    for mut walk in state.store.open_walks(project_id).await? {
        let mut steps = walk.steps.iter_mut();
        let Some(step) = steps.find(|s| s.kind == StepKind::Plan && !s.is_over()) else {
            continue;
        };
        if newer == Some(walk.id.as_str()) {
            continue;
        }
        (step.state, step.note) = match newer {
            Some(_) => (
                StepState::Skipped,
                Some("Another plan took its place.".into()),
            ),
            None => (
                StepState::Done,
                Some("You approved it. Its tasks are on the Board.".into()),
            ),
        };
        walk.state = WalkState::Done;
        state.store.keep_walk(&mut walk).await?;
    }
    Ok(())
}

async fn say(
    state: &AppState,
    project_id: &str,
    words: &str,
    steps: Vec<WalkStep>,
    place: &TalkPlace,
) -> AppResult<Walk> {
    if words.trim().is_empty() {
        return Err(invalid("Write something first."));
    }
    let project = state.store.get_project(project_id).await?;
    require_trust(&project)?;
    // Looked for before anything is kept.
    let mut there = Store::new_walk(project_id, words, steps, None);
    put(state, &mut there, place).await?;
    state.store.keep_walk(&mut there).await?;
    Ok(there)
}

/// Which branch a merge brings, and which one gets it. The card shows it, and [`walk_start`] keeps to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, specta::Type)]
pub struct WalkEnds {
    /// The branch that is brought in.
    pub from: String,
    /// The branch that gets it.
    pub into: String,
    /// That one is made first.
    pub is_new: bool,
}

/// A request to begin with.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct NewWalk {
    /// The project.
    pub project_id: String,
    /// The words of the user, with everything that they said about it.
    pub request: String,
    /// What was understood of it.
    pub understood: Understood,
    /// How the step works that changes files.
    pub way: TaskWay,
    /// The branch that the user chose: a merge without a name comes into it, and changes are made on it.
    pub branch: Option<BranchChoice>,
    /// What the user saw of its merge. When it would go somewhere else now, nothing begins.
    pub ends: Option<WalkEnds>,
    /// Its merge waits for a click of its own, because the user asked for it in another project.
    pub waits: bool,
    /// Where it stands.
    #[serde(default)]
    pub place: TalkPlace,
}

/// The steps of a request, and its merge. The branch that the user chose counts more than the one that is checked out. What
/// cannot be done is said here, before anything begins.
async fn steps_for(
    project: &Project,
    understood: &Understood,
    branch: Option<&BranchChoice>,
) -> AppResult<(Vec<WalkStep>, Option<WalkMerge>)> {
    if understood.place == AskedPlace::New && branch.is_none() {
        return Err(invalid("Choose the name of the new branch first."));
    }
    let here = match branch {
        Some(chosen) => Some(chosen.name.clone()),
        None => Git.folder(Path::new(&project.root_path)).await?.branch,
    };
    let mut understood = understood.clone();
    if understood.place == AskedPlace::New {
        // The name that the user sees and can change is the one that counts.
        understood.branch = None;
    }
    let (steps, merge) = steps_of(&understood, here.as_deref()).map_err(invalid)?;
    let new = branch.filter(|b| b.is_new);
    if let (Some(new), Some(merge)) = (new, &merge) {
        require_own_name(&named(&new.name)?)?;
        let merged_at = steps.iter().position(|s| s.kind == StepKind::Prepare);
        let is_changed = |some: &[WalkStep]| some.iter().any(|s| s.kind == StepKind::Change);
        if merge.from == new.name && !is_changed(&steps[..merged_at.unwrap_or(0)]) {
            return Err(invalid(format!(
                "The new branch {} has nothing to merge yet. Choose the branch that has the work.",
                new.name
            )));
        }
        if merge.from != new.name && merge.into != new.name && !is_changed(&steps) {
            return Err(invalid(format!(
                "You chose the new branch {}, but the request merges into {1}. Choose {1} above, or write that the new branch gets the merge.",
                new.name, merge.into
            )));
        }
    }
    Ok((steps, merge))
}

/// Which branch gets which one, when this request begins now. `None` when it has no merge. Nothing changes.
#[tauri::command]
pub async fn walk_ends(
    state: State<'_, AppState>,
    project_id: String,
    understood: Understood,
    branch: Option<BranchChoice>,
) -> AppResult<Option<WalkEnds>> {
    let project = state.store.get_project(&project_id).await?;
    let (_, merge) = steps_for(&project, &understood, branch.as_ref()).await?;
    Ok(merge.map(|m| ends_of(&m, branch.as_ref())))
}

fn ends_of(merge: &WalkMerge, branch: Option<&BranchChoice>) -> WalkEnds {
    WalkEnds {
        from: merge.from.clone(),
        into: merge.into.clone(),
        is_new: branch.is_some_and(|b| b.is_new && b.name == merge.into),
    }
}

/// Makes a request of what was understood, and begins with it.
#[tauri::command]
pub async fn walk_start(
    app: AppHandle,
    state: State<'_, AppState>,
    walk: NewWalk,
) -> AppResult<WalkView> {
    let walk = add(&state, walk).await?;
    begin(&app, &state, &walk.id, false)?;
    Ok(state.store.get_walk(&walk.id).await?.into())
}

/// [`walk_start`] without beginning.
pub async fn add(state: &AppState, new: NewWalk) -> AppResult<Walk> {
    let project = state.store.get_project(&new.project_id).await?;
    require_trust(&project)?;
    let understood = &new.understood;
    let (steps, merge) = steps_for(&project, understood, new.branch.as_ref()).await?;
    let ends = merge.as_ref().map(|m| ends_of(m, new.branch.as_ref()));
    if let (Some(seen), Some(now)) = (&new.ends, &ends) {
        if seen != now {
            return Err(invalid(format!(
                "Another branch is checked out now: {} would go into {}. Look at it, then start again.",
                now.from, now.into
            )));
        }
    }
    let mut walk = Store::new_walk(&project.id, &new.request, steps, merge);
    put(state, &mut walk, &new.place).await?;
    (walk.way, walk.branch, walk.waits) = (new.way, new.branch.clone(), new.waits);
    let others = state.store.list_projects(&project.workspace_id).await?;
    let others = others.into_iter().filter(|p| p.id != project.id);
    walk.linked = others
        .filter_map(|p| {
            let asked = understood.projects.iter().find(|a| a.name == p.name)?;
            Some(LinkedProject {
                id: p.id,
                name: p.name,
                why: asked.why.clone(),
                keeps_settings: false,
                changes: asked.changes,
            })
        })
        .collect();
    state.store.keep_walk(&mut walk).await?;
    Ok(walk)
}

/// Goes on with a request where it stands: tries a step again, or goes on after the user did theirs. `is_sure` gives the
/// branch its merge also when something speaks against it, and is the yes to a change that waits for one.
#[tauri::command]
pub async fn walk_go_on(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    is_sure: bool,
) -> AppResult<()> {
    begin(&app, &state, &id, is_sure)
}

/// Looks once more at something that was looked at already: the tests run again, or Claude Code reads the merge again.
#[tauri::command]
pub async fn walk_repeat(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    step: u32,
) -> AppResult<()> {
    repeat(&state, &id, step).await?;
    begin(&app, &state, &id, false)
}

/// [`walk_repeat`] without beginning.
pub async fn repeat(state: &AppState, id: &str, step: u32) -> AppResult<()> {
    // One that was stopped goes on only when the user says so, and this would go on with all of it.
    let is_stopped = as_it_is(state, state.store.get_walk(id).await?).state == WalkState::Stopped;
    let _ticket = reserve(state, id)?;
    let mut walk = state.store.get_walk(id).await?;
    if is_stopped || !walk.repeat(step as usize) {
        return Err(invalid("This cannot be done again any more."));
    }
    Ok(state.store.keep_walk(&mut walk).await?)
}

/// Stops a request, with the task that works on it. It can go on later.
#[tauri::command]
pub async fn walk_stop(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.runs.cancel(&run_id(&id));
    let walk = state.store.get_walk(&id).await?;
    let step = walk.current().map(|at| &walk.steps[at]);
    let running = step.filter(|s| s.state == StepState::Running);
    if let Some(task) = running.and_then(|s| s.task_id.as_ref()) {
        state.work.pause_task(task).await?;
    }
    Ok(())
}

/// Leaves out the step where a request stands. For a merge that is every step of it: its branch stays as it is.
#[tauri::command]
pub async fn walk_leave_out(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    leave_out(&state, &id).await?;
    begin(&app, &state, &id, false)
}

/// [`walk_leave_out`] without going on.
pub async fn leave_out(state: &AppState, id: &str) -> AppResult<()> {
    let _ticket = reserve(state, id)?;
    let mut walk = state.store.get_walk(id).await?;
    let Some(at) = walk.current() else {
        return Ok(());
    };
    if walk.is_in_merge(at) {
        let_go(state, &walk).await?;
        walk.leave_out_merge();
    } else {
        let task = walk.steps[at].task_id.clone();
        walk.steps[at].state = match task {
            Some(task) => leave_out_task(state, &task).await?,
            None => StepState::Skipped,
        };
    }
    Ok(state.store.keep_walk(&mut walk).await?)
}

/// Skips the task of a step, and gives what the step is then. An open task would bring its work into the folder later. Its work
/// stays in git.
async fn leave_out_task(state: &AppState, id: &str) -> AppResult<StepState> {
    match state.store.get_task(id).await?.status {
        // It was taken on the Board meanwhile.
        TaskStatus::Done => return Ok(StepState::Done),
        // The user works on it by hand, and ends that on the Board.
        TaskStatus::Skipped | TaskStatus::WithYou => {}
        _ => {
            state.work.skip(&Git, state.data_dir(), id).await?;
        }
    }
    Ok(StepState::Skipped)
}

/// Goes on without the look at a merge that cannot be done now, such as when Claude Code is at its limit. The merge itself stays,
/// and then waits for a click.
#[tauri::command]
pub async fn walk_skip_look(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    {
        let _ticket = reserve(&state, &id)?;
        let mut walk = state.store.get_walk(&id).await?;
        if !walk.skip_look() {
            return Err(invalid("There is nothing to look at now."));
        }
        state.store.keep_walk(&mut walk).await?;
    }
    begin(&app, &state, &id, false)
}

/// The user did the step that only they do: a commit, a push or a pull request.
#[tauri::command]
pub async fn walk_did_it(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    {
        let _ticket = reserve(&state, &id)?;
        let mut walk = state.store.get_walk(&id).await?;
        let at = walk.current().filter(|at| walk.steps[*at].kind.is_users());
        let at =
            at.ok_or_else(|| invalid("There is nothing for you to do in this request now."))?;
        if walk.steps[at].kind == StepKind::Push {
            require_pushed(&state, &walk).await?;
        }
        walk.steps[at].state = StepState::Done;
        state.store.keep_walk(&mut walk).await?;
    }
    begin(&app, &state, &id, false)
}

/// Looks into git whether the branch of a request was pushed. Leaving the step out needs no look.
pub async fn require_pushed(state: &AppState, walk: &Walk) -> AppResult<()> {
    let project = state.store.get_project(&walk.project_id).await?;
    let root = Path::new(&project.root_path);
    let Some((remote, _)) = Git.remote(root).await? else {
        return Ok(());
    };
    // Also when the merge was there already: the push is about the branch that has it.
    let branch = match (&walk.merge, &walk.branch) {
        (Some(merge), _) => Some(merge.into.clone()),
        (None, Some(branch)) => Some(branch.name.clone()),
        (None, None) => Git.folder(root).await?.branch,
    };
    let Some(branch) = branch else {
        return Ok(());
    };
    let here = format!("refs/heads/{branch}");
    if Git.as_shared(root, None, &branch).await?.is_none() {
        return Ok(());
    }
    let left = beside_remote(root, &remote, Some(&branch), &here).await?.0;
    match left {
        0 => Ok(()),
        n => Err(invalid(format!(
            "{} of {branch} not on {remote} yet. Push first, or leave this step out.",
            match n {
                1 => "1 commit is".to_owned(),
                n => format!("{n} commits are"),
            }
        ))),
    }
}

/// Goes on with a merge without asking the remote: what is on this computer counts.
#[tauri::command]
pub async fn walk_use_here(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    use_here(&state, &id).await?;
    begin(&app, &state, &id, false)
}

/// [`walk_use_here`] without going on.
pub async fn use_here(state: &AppState, id: &str) -> AppResult<()> {
    let _ticket = reserve(state, id)?;
    let mut walk = state.store.get_walk(id).await?;
    let is_first = walk
        .current()
        .is_some_and(|at| walk.steps[at].kind == StepKind::Prepare);
    match &mut walk.merge {
        Some(merge) if is_first && merge.can_use_here => {
            (merge.only_here, merge.can_use_here) = (true, false);
        }
        _ => return Err(invalid("This merge does not wait for the remote.")),
    }
    Ok(state.store.keep_walk(&mut walk).await?)
}

/// So long a talk stays in the bin.
const KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// A message in the bin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, specta::Type)]
pub struct BinnedWalk {
    /// The message.
    pub view: WalkView,
    /// When its talk came into the bin.
    pub binned_at: i64,
}

/// The messages of one talk only, without the part that another one shares with it.
async fn own_messages(state: &AppState, id: &str) -> AppResult<(Id, Vec<Walk>)> {
    let walk = state.store.get_walk(id).await?;
    let first = walk.thread.unwrap_or(walk.id);
    let all = state.store.list_thread(&first).await?;
    Ok((first, all))
}

/// Puts a whole talk into the bin. What it did stays, also in git, and it can be taken out again for 30 days.
#[tauri::command]
pub async fn walk_bin(state: State<'_, AppState>, id: String) -> AppResult<()> {
    empty_bin(&state, now_ms() - KEPT_MS).await?;
    let (first, all) = own_messages(&state, &id).await?;
    // Nothing of it may go on while it is thrown away.
    let _tickets: Vec<RunTicket> = all
        .iter()
        .map(|w| reserve(&state, &w.id))
        .collect::<AppResult<_>>()?;
    Ok(state.store.bin_talk(&first, Some(now_ms())).await?)
}

/// Takes a talk out of the bin again.
#[tauri::command]
pub async fn walk_put_back(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let (first, _) = own_messages(&state, &id).await?;
    Ok(state.store.bin_talk(&first, None).await?)
}

/// What is in the bin of a workspace.
#[tauri::command]
pub async fn walk_binned(
    state: State<'_, AppState>,
    workspace_id: String,
) -> AppResult<Vec<BinnedWalk>> {
    empty_bin(&state, now_ms() - KEPT_MS).await?;
    let all = state.store.list_binned(&workspace_id).await?.into_iter();
    Ok(all
        .map(|(binned_at, walk)| BinnedWalk {
            view: as_it_is(&state, walk).into(),
            binned_at,
        })
        .collect())
}

/// Forgets the talks that came into the bin before this time. One that another talk goes on from stays, because its words belong to that one too.
pub async fn empty_bin(state: &AppState, before: i64) -> AppResult<()> {
    let mut talks: std::collections::BTreeMap<Id, Vec<Walk>> = Default::default();
    for walk in state.store.list_binned_before(before).await? {
        let first = walk.thread.clone().unwrap_or_else(|| walk.id.clone());
        talks.entry(first).or_default().push(walk);
    }
    for talk in talks.into_values() {
        let mut is_needed = false;
        for walk in &talk {
            is_needed |= state.store.is_walk_followed(&walk.id).await?;
        }
        if !is_needed {
            forget(state, &talk).await?;
        }
    }
    Ok(())
}

/// Forgets these messages, and the merges of them that no branch got.
async fn forget(state: &AppState, talk: &[Walk]) -> AppResult<()> {
    for walk in talk {
        if let Err(e) = let_go(state, walk).await {
            // The folder of the project can be gone. Its words go all the same.
            tracing::warn!(error = %e.message, "the merge of a request was not put away");
        }
        state.store.delete_walk(&walk.id).await?;
    }
    Ok(())
}

/// Forgets a talk for good. What it did stays, also in git.
#[tauri::command]
pub async fn walk_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let (_, all) = own_messages(&state, &id).await?;
    let _tickets: Vec<RunTicket> = all
        .iter()
        .map(|w| reserve(&state, &w.id))
        .collect::<AppResult<_>>()?;
    forget(&state, &all).await
}

/// Answers a question about a request. Nothing changes.
#[tauri::command]
pub async fn walk_ask(
    state: State<'_, AppState>,
    id: String,
    question: String,
) -> AppResult<WalkView> {
    let question = question.trim();
    if question.is_empty() {
        return Err(invalid("Write your question first."));
    }
    let ticket = reserve(&state, &id)?;
    let mut walk = state.store.get_walk(&id).await?;
    let project = state.store.get_project(&walk.project_id).await?;
    require_trust(&project)?;
    let root = Path::new(&project.root_path);
    let rules = state.work.rules_text(&project).await?;
    let told = told_in_talk(&state, &walk).await?;
    let planner = planner(&state).await?;
    let hear = |event: PlanningEvent| {
        if let PlanningEvent::Started { canceller, .. } = event {
            ticket.started(canceller);
        }
    };
    let answer = planner.answer_about(&project, root, [question, &rules, &told], hear);
    let answer = answer.await?;
    walk.talk.push(WalkTalk {
        question: question.to_owned(),
        answer: answer.text,
        at: u32::try_from(walk.steps_over()).ok(),
    });
    state.store.keep_walk(&mut walk).await?;
    Ok(walk.into())
}

/// Most characters that a question is told of the messages before.
const MAX_TOLD: usize = 24_000;

/// What the talk found until now, for a question at its end. What is too long loses its beginning.
async fn told_in_talk(state: &AppState, walk: &Walk) -> AppResult<String> {
    let mut before = String::new();
    for earlier in whole_talk(state, &walk.id).await? {
        if earlier.id == walk.id {
            break;
        }
        before += &format!("{}\n\n", told_so_far(&earlier));
    }
    let too_many = before.chars().count().saturating_sub(MAX_TOLD);
    let before: String = before.chars().skip(too_many).collect();
    Ok(match before.is_empty() {
        true => told_so_far(walk),
        false => format!(
            "Earlier in this talk:\n{before}\nNow:\n{}",
            told_so_far(walk)
        ),
    })
}

/// What a request found until now, for a question about it.
fn told_so_far(walk: &Walk) -> String {
    let mut told = match walk.steps.is_empty() {
        true => format!("This is a talk. It began with:\n{}\n", walk.request),
        false => format!("The question is about this request:\n{}\n", walk.request),
    };
    if let Some(merge) = &walk.merge {
        told += &format!("\nIt merges {} into {}.", merge.from, merge.into);
        if !merge.commit.is_empty() {
            told += &format!(" The merge is the commit {}.", merge.commit);
        }
    }
    for step in &walk.steps {
        let note = step.note.as_deref().unwrap_or_default();
        told += &format!("\nStep {}: {}. {note}", step.kind, step.state);
        if let Some(safety) = &step.safety {
            told += &format!("\n{}", safety.text);
            for risk in &safety.risks {
                told += &format!("\n- {}", risk.words);
            }
        }
        for fit in &step.fits {
            told += &format!("\n- {} (needed in {})", fit.words, fit.place);
        }
        for check in &step.checks {
            told += &format!("\n- {:?}: {}", check.status, check.detail);
        }
        if let Some(path) = &step.document {
            told += &format!("\nThe document is {path}.");
        }
    }
    for talk in &walk.talk {
        told += &format!(
            "\n\nAsked before: {}\nThe answer: {}",
            talk.question, talk.answer
        );
    }
    told
}

fn reserve(state: &AppState, id: &str) -> AppResult<RunTicket> {
    let ticket = state.runs.reserve_for(&run_id(id), Job::Walking);
    ticket.ok_or_else(|| AppError::new("busy", "This request is being worked on now."))
}

/// Works on a request in the background, and tells the window.
fn begin(app: &AppHandle, state: &AppState, id: &str, is_sure: bool) -> AppResult<()> {
    let ticket = reserve(state, id)?;
    let (app, id) = (app.clone(), id.to_owned());
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let project_id = match state.store.get_walk(&id).await {
            Ok(walk) => {
                // Who lets it go on wants to have it.
                let first = walk.thread.as_ref().unwrap_or(&walk.id);
                if let Err(e) = state.store.bin_talk(first, None).await {
                    tracing::warn!(error = %e, "a talk stays in the bin");
                }
                walk.project_id
            }
            Err(e) => {
                tracing::warn!(error = %e, "a request cannot be read");
                return;
            }
        };
        let teller = app.clone();
        let hears = Hears {
            walk: Arc::new(move |walk| {
                let event = WalkChangedEvent {
                    view: walk.clone().into(),
                };
                if let Err(e) = event.emit(&teller) {
                    tracing::warn!(error = %e, "failed to tell the window about a request");
                }
            }),
            work: Arc::new(announce_work(app.clone(), project_id)),
        };
        if let Err(e) = work_through(&state, &id, ticket, is_sure, &hears).await {
            tracing::warn!(error = %e.message, "a request was not kept");
        }
    });
    Ok(())
}

/// What came of a step.
enum Ended {
    /// It is over.
    Over,
    /// The user has to do something, for this reason.
    NeedsYou(String),
}

/// Works through the steps of a request until it is over, needs the user, or is stopped.
pub async fn work_through(
    state: &AppState,
    id: &str,
    ticket: RunTicket,
    is_sure: bool,
    hears: &Hears,
) -> AppResult<Walk> {
    let mut walk = state.store.get_walk(id).await?;
    let project = state.store.get_project(&walk.project_id).await?;
    walk.state = WalkState::Running;
    // A yes to something else is none to a merge that comes after it.
    let is_sure = is_sure && walk.agree();
    while let Some(at) = walk.current() {
        if ticket.is_stopped() {
            walk.state = WalkState::Stopped;
            break;
        }
        walk.steps[at].state = StepState::Running;
        walk.steps[at].note = None;
        keep(state, &mut walk, hears).await?;
        let mut going = Going {
            state,
            project: &project,
            ticket: &ticket,
            hears,
            is_sure,
        };
        let ended = going.step(&mut walk, at).await;
        if ticket.is_stopped() && !matches!(ended, Ok(Ended::Over)) {
            walk.steps[at].state = StepState::Waiting;
            walk.state = WalkState::Stopped;
            break;
        }
        let why = match ended {
            Ok(Ended::Over) => {
                let step = &mut walk.steps[at];
                if step.state == StepState::Running {
                    step.state = StepState::Done;
                }
                continue;
            }
            Ok(Ended::NeedsYou(why)) => why,
            Err(e) => e.message,
        };
        // It may stand at an earlier step now.
        let at = walk.current().unwrap_or(at);
        walk.steps[at].state = StepState::NeedsYou;
        // The output of a test can stand in it, and the next message of the talk is told it.
        walk.steps[at].note = Some(mask(&why));
        walk.state = WalkState::NeedsYou;
        break;
    }
    if walk.current().is_none() {
        walk.state = WalkState::Done;
    }
    // Before the window hears of it, so that a click on "Go on" finds it free.
    drop(ticket);
    keep(state, &mut walk, hears).await?;
    Ok(walk)
}

async fn keep(state: &AppState, walk: &mut Walk, hears: &Hears) -> AppResult<()> {
    state.store.keep_walk(walk).await?;
    (hears.walk)(walk);
    Ok(())
}

/// Forgets the merge that no branch got.
async fn let_go(state: &AppState, walk: &Walk) -> AppResult<()> {
    let commit = walk.merge.as_ref().map(|m| m.commit.as_str());
    if let Some(commit) = commit.filter(|c| !c.is_empty()) {
        let project = state.store.get_project(&walk.project_id).await?;
        Git.let_go_merge(Path::new(&project.root_path), commit)
            .await?;
    }
    Ok(())
}

/// Folders that a session may read, each with the files in it that it must not.
type Folders = Vec<(PathBuf, Vec<String>)>;

/// The work on one step.
struct Going<'a> {
    state: &'a AppState,
    project: &'a Project,
    ticket: &'a RunTicket,
    hears: &'a Hears,
    is_sure: bool,
}

impl Going<'_> {
    fn root(&self) -> &Path {
        Path::new(&self.project.root_path)
    }

    async fn step(&mut self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        match walk.steps[at].kind {
            StepKind::Prepare => self.prepare(walk, at).await,
            StepKind::Changes => self.changes(walk, at).await,
            StepKind::Fits => self.fits(walk, at).await,
            StepKind::Safe => self.look(walk, at).await,
            StepKind::Test => self.test(walk, at).await,
            StepKind::Land => self.land(walk, at).await,
            StepKind::Answer => self.task(walk, at, TaskWay::Answer).await,
            StepKind::Document => self.document(walk, at).await,
            StepKind::Change => {
                if let Some(why) = walk.asks_first(at) {
                    walk.steps[at].agreed = Some(false);
                    return Ok(Ended::NeedsYou(why));
                }
                // The tests can have failed since it was asked. Then nothing waits for a yes any more.
                walk.steps[at].agreed = walk.steps[at].agreed.filter(|is_yes| *is_yes);
                let way = walk.way;
                self.task(walk, at, way).await
            }
            StepKind::Plan => Ok(Ended::NeedsYou(
                "Nothing starts before you approve it.".into(),
            )),
            StepKind::Commit => Ok(Ended::NeedsYou(
                "Look at your changes and commit them.".into(),
            )),
            StepKind::Push => Ok(Ended::NeedsYou("Push the branch when you want.".into())),
            StepKind::PullRequest => Ok(Ended::NeedsYou(
                "Open the pull request when you want.".into(),
            )),
        }
    }

    /// Makes the merge on no branch. Where both sides changed the same lines, the user decides first.
    async fn prepare(&self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let Some(mut merge) = walk.merge.clone() else {
            return Err(invalid("This request has no merge."));
        };
        let_go(self.state, walk).await?;
        let (from, into) = (named(&merge.from)?, named(&merge.into)?);
        self.make_new(walk, &into).await?;
        merge.can_use_here = false;
        let remote = match newest(self.state, self.project, &from, &into, merge.only_here).await {
            Ok(remote) => remote,
            Err(e) => {
                merge.can_use_here = e.code == BESIDE_REMOTE;
                walk.merge = Some(merge);
                return Err(e);
            }
        };
        merge.remote = remote.clone();
        (merge.ours, merge.commit) = (String::new(), String::new());
        let source = source(&from, remote.as_deref());
        match Git.prepare_merge(self.root(), &source, &into).await? {
            Prepared::Nothing => {
                let full = match &remote {
                    Some(remote) => format!("refs/remotes/{remote}/{}", from.name()),
                    None => format!("refs/heads/{}", from.name()),
                };
                // The questions about it still get their answer: the merge from then is looked at.
                if let Some((ours, commit)) = Git.brought_by(self.root(), &full, &into).await? {
                    walk.steps[at].note = Some(format!(
                        "{} has everything of {} already, since the merge {}. Nothing is merged now. What came with it is looked at.",
                        into.name(),
                        source.name(),
                        commit.get(..7).unwrap_or(&commit)
                    ));
                    (merge.ours, merge.commit) = (ours, commit);
                    walk.merge = Some(merge);
                    walk.leave_out_landing("It was there already.");
                    return Ok(Ended::Over);
                }
                walk.merge = Some(merge);
                let note = format!(
                    "{} has everything of {} already. Nothing was merged, so nothing was looked at or tested.",
                    into.name(),
                    source.name()
                );
                walk.steps[at].note = Some(note);
                walk.steps[at].state = StepState::Done;
                walk.leave_out_merge();
                return Ok(Ended::Over);
            }
            Prepared::Ready(ready) => (merge.ours, merge.commit) = (ready.ours, ready.commit),
            Prepared::Clash(clash) => {
                let kept = keep_clash(
                    self.state,
                    self.project,
                    &from,
                    remote.as_deref(),
                    &into,
                    clash,
                );
                let draft = kept.await?;
                if !draft.is_decided() {
                    walk.merge = Some(merge);
                    return Ok(Ended::NeedsYou(match draft.files.len() {
                        1 => "One file was changed on both sides. Decide which lines stay, then go on.".into(),
                        n => format!("{n} files were changed on both sides. Decide which lines stay, then go on."),
                    }));
                }
                merge.commit = self.decided(&source, &draft).await?;
                merge.ours = draft.ours;
            }
        }
        walk.steps[at].note = Some(format!(
            "{} is merged into a copy of {}. Your branch is as it was.",
            source.name(),
            into.name()
        ));
        walk.merge = Some(merge);
        Ok(Ended::Over)
    }

    /// Makes the branch that gets the merge, when the user chose a new one. Nothing is checked out. What comes after it works there.
    async fn make_new(&self, walk: &mut Walk, into: &PlanBranch) -> AppResult<()> {
        let new = walk
            .branch
            .clone()
            .filter(|b| b.is_new && b.name == into.name());
        let Some(new) = new else {
            return Ok(());
        };
        Git.make_branch(self.root(), into, &named(&new.base)?)
            .await?;
        walk.branch = Some(BranchChoice {
            base: new.name.clone(),
            is_new: false,
            ..new
        });
        keep(self.state, walk, self.hears).await
    }

    async fn decided(&self, source: &Source, draft: &MergeDraft) -> AppResult<String> {
        let seen = (draft.ours.as_str(), draft.theirs.as_str());
        let commit = Git.merge_to_try(self.root(), source, seen, &draft.decisions);
        let commit = commit.await?;
        Git.hold_merge(self.root(), &commit).await?;
        Ok(commit)
    }

    /// Lets git count what the merge brings.
    async fn changes(&self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let merge = prepared(walk)?;
        let files = Git.brought_files(self.root(), &merge.ours, &merge.commit);
        let files = files.await?;
        let commits = Git
            .count(self.root(), &merge.commit, &[&merge.ours])
            .await?;
        let step = &mut walk.steps[at];
        let mut note = format!(
            "{}, {}.",
            counted(commits as usize, "commit"),
            counted(files.len(), "changed file")
        );
        for (sort, word) in [
            (FileSort::Migration, "database migration"),
            (FileSort::Config, "settings file"),
            (FileSort::Dependencies, "library list"),
        ] {
            let count = files.iter().filter(|f| f.sort == sort).count();
            if count > 0 {
                note += &format!(" {}.", counted(count, word));
            }
        }
        (step.commits, step.files, step.note) = (commits, files, Some(note));
        Ok(Ended::Over)
    }

    /// Compares by rules what the merge needs with what the linked projects have. No value of a setting is kept.
    async fn fits(&self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let merge = prepared(walk)?;
        let changes = walk.steps.iter().find(|s| s.kind == StepKind::Changes);
        let changed: Vec<String> = changes
            .map(|s| s.files.iter().map(|f| f.path.clone()).collect())
            .unwrap_or_default();
        let is_changed = |path: &str| is_of_use(path) && changed.iter().any(|c| c == path);
        let (before, after, own) = (
            Git.files_at(self.root(), &merge.ours, is_changed).await?,
            Git.files_at(self.root(), &merge.commit, is_changed).await?,
            Git.files_at(self.root(), &merge.commit, is_settings)
                .await?,
        );
        let (before, after, own) = (texts(before), texts(after), texts(own));
        let (mut fits, mut notes, mut unread) = (Vec::new(), Vec::new(), Vec::new());
        for linked in &mut walk.linked {
            let other = self.state.store.get_project(&linked.id).await?;
            let read = settings_there(Path::new(&other.root_path), &merge.from).await;
            let (place, files) = match read {
                Ok(read) => read,
                Err(e) => {
                    tracing::debug!(error = %e, "a linked project cannot be read");
                    let words = format!("{} could not be read.", linked.name);
                    notes.push(words.clone());
                    unread.push(Unread {
                        project: linked.name.clone(),
                        words,
                    });
                    continue;
                }
            };
            let sides = Sides {
                project: &self.project.name,
                before: &before,
                after: &after,
                own: &own,
                other: &files,
                branch: &merge.from,
            };
            let Some(found) = compare_sides(&linked.id, &linked.name, &sides) else {
                notes.push(format!(
                    "{} keeps no settings for this project.",
                    linked.name
                ));
                continue;
            };
            linked.keeps_settings = true;
            let count = |state: FitState| found.iter().filter(|f| f.state == state).count();
            let unsure = count(FitState::Unclear);
            notes.push(match (found.len(), count(FitState::Missing)) {
                (0, _) => format!("Nothing new is needed from {}.", linked.name),
                (all, 0) if unsure > 0 => format!(
                    "{} looked up in {}, and {unsure} not sure.",
                    counted(all, "name"),
                    linked.name
                ),
                (all, 0) => format!("{} looked up in {}.", counted(all, "name"), linked.name),
                (all, missing) => format!(
                    "{missing} of {} missing in {}.",
                    counted(all, "name"),
                    linked.name
                ),
            });
            notes.push(format!("It was read as {place} has it on this computer."));
            fits.extend(found);
        }
        if fits.iter().any(|f| f.state != FitState::Has) {
            notes.push("What Vault or a server sets by itself cannot be seen from here.".into());
        }
        if walk.linked.is_empty() {
            notes.push("There is no linked project to look at.".into());
        }
        let step = &mut walk.steps[at];
        (step.fits, step.unread, step.note) = (fits, unread, Some(notes.join(" ")));
        Ok(Ended::Over)
    }

    /// The folders of linked projects that a session may read, each with the files that it must not, and what it is told.
    async fn linked_for_look(&self, walk: &Walk) -> AppResult<(Folders, String, Vec<Unread>)> {
        let (mut folders, mut told, mut unread) = (Vec::new(), String::new(), Vec::new());
        for linked in &walk.linked {
            let other = self.state.store.get_project(&linked.id).await?;
            told += &format!("\nLinked project {}: {}", linked.name, linked.why);
            if linked.keeps_settings {
                told += " Rules compared its settings. You do not get its files.";
            } else if other.trusted_at.is_none() {
                told += " You cannot read it.";
                unread.push(Unread {
                    project: linked.name.clone(),
                    words: format!(
                        "Claude Code did not read {}: you did not say yet that you trust it.",
                        linked.name
                    ),
                });
            } else {
                told += &format!(" Its folder is {}.", other.root_path);
                folders.push((PathBuf::from(other.root_path), other.settings.copied_files));
            }
        }
        for fit in walk.steps.iter().flat_map(|s| &s.fits) {
            told += &format!("\n- {} (needed in {})", fit.words, fit.place);
        }
        Ok((folders, told, unread))
    }

    /// Claude Code reads the project as it would be, and answers.
    async fn look(&self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let merge = prepared(walk)?;
        let files = walk.steps.iter().find(|s| s.kind == StepKind::Changes);
        let files = files.map(|s| s.files.clone()).unwrap_or_default();
        let patch = Git
            .change_between(self.root(), &merge.ours, &merge.commit)
            .await?;
        let patch = without_secrets(&patch);
        let mut change: String = patch.chars().take(MAX_CHANGE).collect();
        if change.len() < patch.len() {
            change += "\n(The rest is too long to show. Read the files.)\n";
        }
        change += "\nEvery file of the change:\n";
        for file in &files {
            change += &format!(
                "{} ({}, +{} -{})\n",
                file.path, file.change, file.added, file.removed
            );
        }
        let (others, linked, unread) = self.linked_for_look(walk).await?;
        let about = format!("{} into {}{linked}", merge.from, merge.into);
        let rules = self.state.work.rules_text(self.project).await?;
        let planner = planner(self.state).await?;
        let (work, data_dir) = (&self.state.work, self.state.data_dir());
        let name = format!("look-{}", walk.id);
        let tree = work
            .open_commit(
                &Git,
                data_dir,
                self.project,
                (name.as_str(), merge.commit.as_str()),
            )
            .await?;
        let (tell, mut started) = mpsc::unbounded_channel();
        let hear = |event: PlanningEvent| {
            if let PlanningEvent::Started {
                run_id, canceller, ..
            } = event
            {
                self.ticket.started(canceller);
                // Nobody listens any more when the answer is there.
                let _ = tell.send(run_id);
            }
        };
        let request = walk.request.clone();
        let told = [request.as_str(), &about, &rules, &change];
        let answer = planner.look_at_merge(self.project, &tree.path, &others, told, &files, hear);
        tokio::pin!(answer);
        let answer = loop {
            tokio::select! {
                Some(run) = started.recv() => {
                    walk.steps[at].run_id = Some(run);
                    keep(self.state, walk, self.hears).await?;
                }
                answer = &mut answer => break answer,
            }
        };
        work.close_commit(&Git, self.project, &tree).await;
        let mut answer = answer?;
        let not_read = unread.iter().map(|u| u.words.clone());
        answer.not_checked.extend(not_read);
        walk.steps[at].note = Some(match answer.risks.len() {
            0 => "Claude Code found nothing that speaks against it.".into(),
            n => format!("Claude Code found {} to look at.", counted(n, "point")),
        });
        (walk.steps[at].safety, walk.steps[at].unread) = (Some(answer), unread);
        Ok(Ended::Over)
    }

    /// What a test without a merge is about, and its name for the user: the files of their folder as they are, also when they are
    /// not committed. Another branch that they chose is tested as it was committed last.
    async fn to_test(&self, walk: &Walk) -> AppResult<(String, String)> {
        let here = Git.folder(self.root()).await?.branch;
        let chosen = walk.branch.as_ref().map(|b| match b.is_new {
            true => b.base.as_str(),
            false => b.name.as_str(),
        });
        let Some(other) = chosen.filter(|name| here.as_deref() != Some(*name)) else {
            let commit = Git.commit_of_folder(self.root()).await?;
            return Ok((commit, "your folder as it is now".into()));
        };
        let branch = named(other)?;
        let (_, mut tips) = Git.tips(self.root(), std::slice::from_ref(&branch)).await?;
        let commit = tips.remove(other);
        let commit =
            commit.ok_or_else(|| invalid(format!("There is no branch {other} any more.")))?;
        Ok((commit, format!("the last commit of {other}")))
    }

    /// Runs the project's own commands: on the merge, or on what the user works on.
    async fn test(&self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let merge = walk.is_in_merge(at).then(|| prepared(walk)).transpose()?;
        let (commit, what) = match &merge {
            Some(merge) => (merge.commit.clone(), "the merge".to_owned()),
            None => self.to_test(walk).await?,
        };
        let Some(checks) = self.run_commands(&walk.id, &commit).await? else {
            return Ok(Ended::NeedsYou("The tests were stopped.".into()));
        };
        let failed = failed(&checks);
        let passed = |c: &Check| c.status == CheckStatus::Passed;
        let is_built = checks.iter().any(passed);
        let is_tested = checks
            .iter()
            .any(|c| passed(c) && c.kind == CheckKind::Test);
        let mut note = match (failed.is_empty(), is_tested, is_built) {
            (true, true, _) => format!("The project's own commands passed. They ran on {what}."),
            (true, false, true) => {
                "Built, but not tested: no test command ran. Look at the commands in the project's settings."
                    .to_owned()
            }
            (true, false, false) => {
                "Not tested: the project has no commands for it. Add them in its settings."
                    .to_owned()
            }
            (false, ..) => format!(
                "{} failed on {what}.",
                counted(failed.len(), "command")
            ),
        };
        if let Some(merge) = merge.filter(|_| !failed.is_empty()) {
            // A test that was red before says nothing about the merge.
            if let Some(before) = self.run_commands(&walk.id, &merge.ours).await? {
                let before = self::failed(&before);
                if failed.iter().all(|kind| before.contains(kind)) {
                    note += &format!(" The same failed on {} before the merge.", merge.into);
                } else {
                    note += &format!(" On {} it passed before the merge.", merge.into);
                }
            }
        }
        let step = &mut walk.steps[at];
        step.state = match failed.is_empty() {
            true => StepState::Done,
            false => StepState::Failed,
        };
        (step.checks, step.note) = (checks, Some(note));
        Ok(Ended::Over)
    }

    /// `None` when the user stopped it.
    async fn run_commands(&self, walk_id: &str, commit: &str) -> AppResult<Option<Vec<Check>>> {
        let (work, data_dir) = (&self.state.work, self.state.data_dir());
        // Two requests can test at the same time.
        let name = format!("test-{walk_id}");
        let what = (name.as_str(), commit);
        let checks = work.try_commit(&Git, data_dir, self.project, what, COMMAND_LIMIT);
        tokio::select! {
            checks = checks => Ok(Some(checks?)),
            () = self.stopped() => Ok(None),
        }
    }

    async fn stopped(&self) {
        while !self.ticket.is_stopped() {
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    }

    /// Gives the branch its merge, unless something speaks against it that the user has not seen.
    async fn land(&mut self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let merge = prepared(walk)?;
        let is_sure = std::mem::take(&mut self.is_sure);
        let into = named(&merge.into)?;
        if !is_sure {
            let is_shared = Facts::read(&self.state.store, self.project)
                .await?
                .is_shared(into.name());
            let why = match walk.verdict().map(|(verdict, _)| verdict) {
                Some(Verdict::NotReady) => "Something is wrong. Look at it before you merge.",
                Some(Verdict::Look) => "Look at the points first. Merge when they are fine.",
                _ if is_shared => {
                    "Your team shares this branch, so the merge waits for your click."
                }
                _ if walk.waits => {
                    "This is another project of your request, so its merge waits for your click."
                }
                _ => "",
            };
            if !why.is_empty() {
                return Ok(Ended::NeedsYou(why.into()));
            }
        }
        // The work of a task never moves while its branch does.
        require_quiet(self.state, &self.project.id, into.name()).await?;
        let landed = Git.land_merge(self.root(), &into, &merge.ours, &merge.commit);
        match landed.await {
            Ok(()) => {}
            Err(GitError::MovedOn { branch }) => {
                walk.begin_merge_again();
                return Ok(Ended::NeedsYou(format!(
                    "{branch} got new commits meanwhile. Go on, and the merge is made and tested again."
                )));
            }
            Err(e) => return Err(e.into()),
        }
        self.forget_draft(&merge).await?;
        walk.steps[at].note = Some(format!(
            "{} has it now. You can undo the merge on the page Branches.",
            into.name()
        ));
        Ok(Ended::Over)
    }

    /// The decisions about this merge are in it now.
    async fn forget_draft(&self, merge: &WalkMerge) -> AppResult<()> {
        let draft = self.state.store.merge_draft(&self.project.id).await?;
        if draft.is_some_and(|d| d.from == merge.from && d.into == merge.into) {
            let forget = self.state.store.keep_merge_draft(&self.project.id, None);
            forget.await?;
        }
        Ok(())
    }

    /// Lets a task write the document, with everything that the other steps found, so that it is not looked up again.
    async fn document(&self, walk: &mut Walk, at: usize) -> AppResult<Ended> {
        let path = match walk.steps[at].document.clone() {
            Some(path) => path,
            None => free_path(self.root(), walk.merge.is_some(), &walk.steps[at].words),
        };
        // Its own step says nothing yet.
        let words = document_words(&walk.steps[at].words, &path, &told_so_far(walk));
        walk.steps[at].document = Some(path.clone());
        let ended = self.task_with(walk, at, TaskWay::Normal, &words).await?;
        let is_there = self.root().join(&path).is_file();
        if matches!(ended, Ended::Over) && walk.steps[at].state != StepState::Skipped && !is_there {
            let said = walk.steps[at].note.take().unwrap_or_default();
            walk.steps[at].note = Some(
                format!("{said} {path} is not in your folder.")
                    .trim()
                    .into(),
            );
        }
        Ok(ended)
    }

    /// Lets a task do it, and waits for its end.
    async fn task(&self, walk: &mut Walk, at: usize, way: TaskWay) -> AppResult<Ended> {
        let words = match walk.steps.len() {
            1 => walk.request.clone(),
            _ => format!(
                "{}\n\nThis is one part of a larger request. Lodestone does the other parts, so do only this one. The whole request:\n{}",
                walk.steps[at].words, walk.request
            ),
        };
        self.task_with(walk, at, way, &words).await
    }

    /// [`Self::task`] with these words.
    async fn task_with(
        &self,
        walk: &mut Walk,
        at: usize,
        way: TaskWay,
        words: &str,
    ) -> AppResult<Ended> {
        let id = match walk.steps[at].task_id.clone() {
            Some(id) => {
                let task = self.state.store.get_task(&id).await?;
                if task.status == TaskStatus::Paused {
                    self.state.work.resume_task(&id).await?;
                }
                id
            }
            None => {
                let branch = walk.branch.clone();
                let work = self.hears.work.clone();
                let on_event = move |event| work(event);
                let made = do_request(self.state, &self.project.id, words, way, branch, on_event);
                let id = made.await?.id;
                // Not before it began: who tries again means the same branch.
                walk.branch = None;
                walk.steps[at].task_id = Some(id.clone());
                keep(self.state, walk, self.hears).await?;
                id
            }
        };
        loop {
            let task = self.state.store.get_task(&id).await?;
            let why = || task.status_reason.clone().unwrap_or_default();
            match task.status {
                TaskStatus::Done => {
                    let said = self.state.store.research_note(&id).await?;
                    let said = said.map(|note| note.text);
                    walk.steps[at].note = said.or(task.summary).map(|s| mask(&s));
                    return Ok(Ended::Over);
                }
                TaskStatus::Skipped => {
                    walk.steps[at].state = StepState::Skipped;
                    return Ok(Ended::Over);
                }
                TaskStatus::NeedsHuman | TaskStatus::Failed | TaskStatus::Blocked => {
                    return Ok(Ended::NeedsYou(format!("The task needs you. {}", why())));
                }
                TaskStatus::WithYou => {
                    return Ok(Ended::NeedsYou("You work on the task by hand.".into()));
                }
                _ if self.ticket.is_stopped() => {
                    return Ok(Ended::NeedsYou("It was stopped.".into()));
                }
                _ => tokio::time::sleep(LOOK_AGAIN).await,
            }
        }
    }
}

/// The files as the comparison takes them.
fn texts(files: Vec<SharedFile>) -> Vec<FileText> {
    let files = files.into_iter();
    files
        .map(|SharedFile { path, text, .. }| FileText { path, text })
        .collect()
}

/// The files with settings of a linked project, and the branch that they were read from. A branch of the same name counts
/// first, as the remote had it last: servers read that one. Nothing is fetched and nothing is checked out.
async fn settings_there(root: &Path, branch: &str) -> Result<(String, Vec<FileText>), GitError> {
    let mut places = Vec::new();
    if let Some((remote, _)) = Git.remote(root).await? {
        let there = Git.remote_branches(root, &remote).await?;
        if there.iter().any(|b| b == branch) {
            let name = format!("{remote}/{branch}");
            places.push((format!("refs/remotes/{name}"), name));
        }
    }
    let own = Git.branches(root).await?;
    if own.iter().any(|b| b.name == branch) {
        places.push((format!("refs/heads/{branch}"), branch.to_owned()));
    }
    let here = own.into_iter().find(|b| b.is_current).map(|b| b.name);
    places.push((
        "HEAD".into(),
        here.unwrap_or_else(|| "its last commit".into()),
    ));
    let (full, name) = places.swap_remove(0);
    let files = Git.files_at(root, &full, is_settings).await?;
    Ok((name, texts(files)))
}

/// Most characters of the name of a file.
const MAX_NAME: usize = 60;

/// A path for a new document that no file has yet. Letters of every language stay in its name.
fn free_path(root: &Path, is_merge: bool, title: &str) -> String {
    let mut name = String::new();
    for c in title.to_lowercase().chars() {
        match c.is_alphanumeric() {
            true => name.push(c),
            false if !name.is_empty() && !name.ends_with('-') => name.push('-'),
            false => {}
        }
    }
    let name: String = name.chars().take(MAX_NAME).collect();
    let name = match name.trim_matches('-') {
        "" => "document",
        name => name,
    };
    let folder = if is_merge { "docs/releases" } else { "docs" };
    let mut path = format!("{folder}/{name}.md");
    let mut number = 2;
    while root.join(&path).exists() {
        path = format!("{folder}/{name}-{number}.md");
        number += 1;
    }
    path
}

/// What the session is told that writes a document.
fn document_words(title: &str, path: &str, facts: &str) -> String {
    format!(
        "Write the document \"{title}\"

Write it to exactly this file, and change no other one: {path}

- It is for people who did not see the work. Begin with what they get from it, in two or three sentences.
- When `.lodestone/layouts/` has a layout that fits, follow it. `.lodestone/layouts/RULES.md` counts for every document.
- The facts below were found already. Use them, and look into the files only for what is missing. Never write that something is safe:
  write what was looked at, what was found, and what nobody checked.
- Say names of settings, and never a value, a password, a key or a token.
- Write in the language of the request, in short simple sentences.

What is known:

{facts}"
    )
}

fn prepared(walk: &Walk) -> AppResult<WalkMerge> {
    let merge = walk.merge.clone().filter(|m| !m.commit.is_empty());
    merge.ok_or_else(|| invalid("The merge is not made yet."))
}

fn failed(checks: &[Check]) -> Vec<CheckKind> {
    let failed = checks.iter().filter(|c| c.status == CheckStatus::Failed);
    failed.map(|c| c.kind).collect()
}

/// "1 commit", "3 commits".
fn counted(count: usize, word: &str) -> String {
    match count {
        1 => format!("1 {word}"),
        n => format!("{n} {word}s"),
    }
}
