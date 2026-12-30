//! Commands for merges that the user clicks: also those where two sides changed the same lines, and the way back. Until the user
//! ends such a merge, no branch and no file changes. No session can reach them.

use std::path::Path;

use lodestone_context::secrets::{is_secret, mask};
use lodestone_domain::conflicts::{Conflict, ConflictPlace, Decision, Explained, MergeDraft, Part};
use lodestone_domain::verify::Check;
use lodestone_domain::walk::{StepKind, Walk, WalkMerge};
use lodestone_domain::Project;
use lodestone_git::{Clash, Git, GitError, MergeTry, PlanBranch, Source};
use lodestone_orchestrator::commands::COMMAND_LIMIT;
use tauri::State;

use super::branches::{invalid, named, planner, require_quiet, require_trust};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Most characters of all places that Claude Code is told at once.
const MAX_PLACES: usize = 60_000;
/// How many lines around a place are told.
const AROUND: usize = 12;

/// Merges a branch into another one, in the user's own repository. When both changed the same lines, nothing changes and the
/// places to decide are given.
#[tauri::command]
pub async fn branch_merge(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    into: String,
) -> AppResult<Option<MergeDraft>> {
    let project = state.store.get_project(&project_id).await?;
    let (branch, base) = (named(&name)?, named(&into)?);
    if branch == base {
        return Err(invalid("A branch cannot be merged into itself."));
    }
    require_quiet(&state, &project_id, &name).await?;
    let root = Path::new(&project.root_path);
    if let Some((remote, _)) = Git.remote(root).await? {
        Git.have_branch(root, &remote, &base).await?;
    }
    begin(&state, &project, &branch, None, &base).await
}

/// Brings the newest commits of any branch into any other one. Without `into` that is the one that is checked out. `from` is
/// taken where it is newest: as the remote has it now, or as it is on this computer. Without `from` it is the same branch of
/// the remote. With `only_here` the remote is not asked, and what is on this computer counts.
#[tauri::command]
pub async fn git_get(
    state: State<'_, AppState>,
    project_id: String,
    from: Option<String>,
    into: Option<String>,
    only_here: bool,
) -> AppResult<Option<MergeDraft>> {
    let project = state.store.get_project(&project_id).await?;
    require_trust(&project)?;
    let root = Path::new(&project.root_path);
    let here = Git.folder(root).await?.branch;
    let is_elsewhere = into.is_some() && into != here;
    let Some(into) = into.or(here) else {
        return Err(invalid("No branch is checked out in your folder."));
    };
    let from = named(from.as_deref().unwrap_or(&into))?;
    let into = named(&into)?;
    if is_elsewhere && from == into {
        return Err(invalid("A branch cannot be merged into itself."));
    }
    let source = newest(&state, &project, &from, &into, only_here).await?;
    begin(&state, &project, &from, source.as_deref(), &into).await
}

/// The code of an error that comes from the remote, so that the user can go on with what is on this computer.
pub(super) const BESIDE_REMOTE: &str = "beside_remote";

/// What this computer knows of `from`, without asking the remote.
async fn known_here(
    root: &Path,
    remote: Option<String>,
    from: &PlanBranch,
    into: &PlanBranch,
) -> AppResult<Option<String>> {
    let is_here = Git.as_shared(root, None, from.name()).await?.is_some();
    if let Some(remote) = &remote {
        Git.have_branch(root, remote, into).await?;
    }
    // The same branch of the remote, or one that only the remote has: as it was when it was asked last.
    let is_there = match &remote {
        Some(remote) => {
            let there = Git.remote_branches(root, remote).await?;
            there.iter().any(|b| b == from.name())
        }
        None => false,
    };
    match (is_here && from != into, is_there) {
        (true, false) => Ok(None),
        // This computer can know newer commits of the remote than its own branch has.
        (true, true) => match &remote {
            Some(known) => match apart(root, known, from.name()).await? {
                (_, 0) => Ok(None),
                (0, _) => Ok(remote),
                _ => {
                    let name = from.name();
                    Err(invalid(format!(
                        "{name} has other commits on this computer than on {known}. Switch to {name} and bring them together first. Nothing was merged."
                    )))
                }
            },
            None => Ok(None),
        },
        (false, true) => Ok(remote),
        (false, false) => Err(invalid(format!(
            "The remote has no branch {} yet.",
            from.name()
        ))),
    }
}

/// Asks the remote, and says which one has `from` newest. `None` when that is this computer. Fails when a merge would leave
/// out commits without a word. With `only_here` nothing is asked.
pub(super) async fn newest(
    state: &AppState,
    project: &Project,
    from: &PlanBranch,
    into: &PlanBranch,
    only_here: bool,
) -> AppResult<Option<String>> {
    let root = Path::new(&project.root_path);
    let remote = Git.remote(root).await?.map(|(name, _)| name);
    if only_here {
        return known_here(root, remote, from, into).await;
    }
    if let Some(remote) = &remote {
        Git.fetch(root, remote).await.map_err(|e| {
            let why = format!("{remote} did not answer, so nobody knows whether it has something newer. Nothing was merged. {e}");
            AppError::new(BESIDE_REMOTE, why)
        })?;
    }
    let there = match &remote {
        Some(remote) => Git.remote_branches(root, remote).await?,
        None => Vec::new(),
    };
    let on = |name: &str| {
        remote
            .as_deref()
            .filter(|_| there.iter().any(|b| b == name))
    };
    let mut is_behind = None;
    let here = Git.folder(root).await?.branch;
    if here.as_deref() != Some(into.name()) {
        if let Some(remote) = on(into.name()) {
            Git.have_branch(root, remote, into).await?;
            match apart(root, remote, into.name()).await? {
                (_, 0) => {}
                // Nothing of this computer is lost, so the branch gets what is new without being checked out.
                (0, _) => is_behind = Some(remote),
                _ => return Err(both_have_own(remote, into)),
            }
        }
    }
    let mut source = on(from.name());
    if from == into {
        if source.is_none() {
            let name = into.name();
            return Err(invalid(format!("The remote has no branch {name} yet.")));
        }
    } else if let Some(remote) = source {
        // What was not pushed yet would be left out without a word.
        match apart(root, remote, from.name()).await? {
            (0, _) => {}
            (_, 0) => source = None,
            _ => return Err(both_have_own(remote, from)),
        }
    }
    if let Some(remote) = is_behind {
        // Only now, when nothing else speaks against the merge, and never below a task that works there.
        require_quiet(state, &project.id, into.name()).await?;
        Git.forward_branch(root, remote, into).await?;
    }
    Ok(source.map(str::to_owned))
}

fn both_have_own(remote: &str, branch: &PlanBranch) -> AppError {
    let why = format!(
        "{0} has other commits on this computer than on {remote}. Switch to {0} and get its newest commits first. Nothing was merged.",
        branch.name()
    );
    AppError::new(BESIDE_REMOTE, why)
}

/// How many commits of a branch only this computer has, and how many only the remote has. It is on the remote.
async fn apart(root: &Path, remote: &str, name: &str) -> Result<(u32, u32), GitError> {
    let Some(here) = Git.as_shared(root, None, name).await? else {
        return Ok((0, 0));
    };
    let there = format!("refs/remotes/{remote}/{name}");
    let own = Git.count(root, &here, &[&there]).await?;
    Ok((own, Git.count(root, &there, &[&here]).await?))
}

async fn begin(
    state: &AppState,
    project: &Project,
    from: &PlanBranch,
    remote: Option<&str>,
    into: &PlanBranch,
) -> AppResult<Option<MergeDraft>> {
    // The work of a task never moves while its branch does.
    require_quiet(state, &project.id, into.name()).await?;
    require_no_other(state, project, from, remote, into).await?;
    let root = Path::new(&project.root_path);
    match Git.merge_source(root, &source(from, remote), into).await? {
        MergeTry::Done(_) => {
            state.store.keep_merge_draft(&project.id, None).await?;
            Ok(None)
        }
        MergeTry::Clash(clash) => {
            let draft = keep_clash(state, project, from, remote, into, clash);
            Ok(Some(draft.await?))
        }
    }
}

/// The merge that waits for the user's decisions, when it is this one. Fails when it is another one: what was decided there
/// would be lost.
async fn require_no_other(
    state: &AppState,
    project: &Project,
    from: &PlanBranch,
    remote: Option<&str>,
    into: &PlanBranch,
) -> AppResult<Option<MergeDraft>> {
    let known = state.store.merge_draft(&project.id).await?;
    let is_same = |k: &MergeDraft| {
        (k.from.as_str(), k.remote.as_deref(), k.into.as_str())
            == (from.name(), remote, into.name())
    };
    if let Some(other) = known.as_ref().filter(|k| !is_same(k)) {
        return Err(invalid(format!(
            "The merge of {} into {} waits for you on the page Code. Finish it, or forget it there first.",
            other.from, other.into
        )));
    }
    Ok(known)
}

/// Keeps a merge that the user has to decide, with what they decided about it already.
pub(super) async fn keep_clash(
    state: &AppState,
    project: &Project,
    from: &PlanBranch,
    remote: Option<&str>,
    into: &PlanBranch,
    clash: Clash,
) -> AppResult<MergeDraft> {
    let known = require_no_other(state, project, from, remote, into).await?;
    let decisions = match known {
        // What was decided already still counts.
        Some(known) if (&known.ours, &known.theirs) == (&clash.ours, &clash.theirs) => {
            return Ok(known);
        }
        // New commits came. What was decided counts for the files where nothing else is open now.
        Some(known) => {
            let is_as_before = |path: &str| {
                let at = |files: &[Conflict]| files.iter().find(|f| f.path == path).cloned();
                at(&known.files) == at(&clash.files)
            };
            let mut decided = known.decisions.clone();
            decided.retain(|d| is_as_before(&d.path));
            decided
        }
        None => Vec::new(),
    };
    let draft = MergeDraft {
        from: from.name().to_owned(),
        remote: remote.map(str::to_owned),
        into: into.name().to_owned(),
        ours: clash.ours,
        theirs: clash.theirs,
        files: clash.files,
        decisions,
        explained: Vec::new(),
    };
    let kept = state.store.keep_merge_draft(&project.id, Some(&draft));
    kept.await?;
    Ok(draft)
}

pub(super) fn source(from: &PlanBranch, remote: Option<&str>) -> Source {
    match remote {
        Some(remote) => Source::remote(remote, from),
        None => Source::branch(from),
    }
}

/// A project and its merge that is not decided yet.
async fn open(state: &AppState, project_id: &str) -> AppResult<(Project, MergeDraft)> {
    let project = state.store.get_project(project_id).await?;
    let draft = state.store.merge_draft(project_id).await?;
    let draft = draft.ok_or_else(|| invalid("No merge waits for you here any more."))?;
    Ok((project, draft))
}

/// The merge of a project that waits for the user's decisions.
#[tauri::command]
pub async fn merge_draft(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Option<MergeDraft>> {
    Ok(state.store.merge_draft(&project_id).await?)
}

/// Keeps what the user decided so far. Nothing is merged.
#[tauri::command]
pub async fn merge_decide(
    state: State<'_, AppState>,
    project_id: String,
    decisions: Vec<Decision>,
) -> AppResult<MergeDraft> {
    let (_, mut draft) = open(&state, &project_id).await?;
    draft.decisions = decisions;
    state
        .store
        .keep_merge_draft(&project_id, Some(&draft))
        .await?;
    Ok(draft)
}

/// Lets Claude Code say what both sides wanted, and which lines it would take. It decides nothing. It is told nothing of
/// files or places that may hold secrets.
#[tauri::command]
pub async fn merge_explain(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<MergeDraft> {
    let (project, draft) = open(&state, &project_id).await?;
    let (numbers, told) = places_to_tell(&draft.files);
    if numbers.is_empty() {
        return Err(invalid(
            "There is nothing here that Claude Code can explain: these files are no text, too long, or may hold secrets.",
        ));
    }
    let planner = planner(&state).await?;
    let sides = [draft.into.as_str(), draft.from.as_str()];
    let answer = planner.explain_merge(&project, sides, &told, numbers.len(), |_| {});
    let explained = answer.await?.places.into_iter().filter_map(|said| {
        let place = *numbers.get(said.place as usize)?;
        Some(Explained { place, ..said })
    });
    let explained = explained.collect();
    // The user may have decided something meanwhile, or begun another merge.
    let (_, mut now) = open(&state, &project_id).await?;
    if (&now.ours, &now.theirs) != (&draft.ours, &draft.theirs) {
        return Err(invalid(
            "This merge is over. Look at the one that is there now.",
        ));
    }
    now.explained = explained;
    state
        .store
        .keep_merge_draft(&project_id, Some(&now))
        .await?;
    Ok(now)
}

/// The places that can be told, with the number of each in the whole merge, and the text about them, where they are counted
/// anew.
fn places_to_tell(files: &[Conflict]) -> (Vec<u32>, String) {
    let (mut numbers, mut told, mut number) = (Vec::new(), String::new(), 0);
    for file in files {
        for (at, part) in file.parts.iter().enumerate() {
            let Part::Place(place) = part else {
                continue;
            };
            let text = one_place(numbers.len(), file, at, place);
            let is_text = !file.is_whole || !(place.ours_is_there && place.theirs_is_there);
            // Its lines would come back changed, and then stand in the file.
            let is_plain = !is_secret(&file.path) && mask(&text) == text;
            if is_text && is_plain && told.len() + text.len() <= MAX_PLACES {
                numbers.push(number);
                told += &text;
            }
            number += 1;
        }
    }
    (numbers, told)
}

fn one_place(number: usize, file: &Conflict, at: usize, place: &ConflictPlace) -> String {
    let same = |at: Option<usize>| match at.and_then(|at| file.parts.get(at)) {
        Some(Part::Same(text)) => text.as_str(),
        _ => "",
    };
    let before: Vec<&str> = same(at.checked_sub(1)).lines().collect();
    let before = before[before.len().saturating_sub(AROUND)..].join("\n");
    let after: Vec<&str> = same(at.checked_add(1)).lines().take(AROUND).collect();
    let side = |name: &str, text: &str, is_there: bool| match is_there {
        true => format!("<{name}>\n{text}</{name}>\n"),
        false => format!("<{name}>(deleted the whole file)</{name}>\n"),
    };
    format!(
        "Place {number}, in {}:\n<before>\n{before}\n</before>\n{}{}{}<after>\n{}\n</after>\n\n",
        file.path,
        side("base", &place.base, true),
        side("ours", &place.ours, place.ours_is_there),
        side("theirs", &place.theirs, place.theirs_is_there),
        after.join("\n")
    )
}

/// Runs the project's own commands on the merge as it is decided, in a folder of its own. Nothing is merged.
#[tauri::command]
pub async fn merge_check(state: State<'_, AppState>, project_id: String) -> AppResult<Vec<Check>> {
    let (project, draft) = open(&state, &project_id).await?;
    require_trust(&project)?;
    let source = source(&named(&draft.from)?, draft.remote.as_deref());
    let seen = (draft.ours.as_str(), draft.theirs.as_str());
    let root = Path::new(&project.root_path);
    let commit = Git
        .merge_to_try(root, &source, seen, &draft.decisions)
        .await?;
    let what = ("merge", commit.as_str());
    let checks = state
        .work
        .try_commit(&Git, state.data_dir(), &project, what, COMMAND_LIMIT);
    Ok(checks.await?)
}

/// Merges with what the user decided, as one commit that can be undone.
#[tauri::command]
pub async fn merge_finish(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    let (project, draft) = open(&state, &project_id).await?;
    if !draft.is_decided() {
        return Err(invalid("Some places are not decided yet."));
    }
    let into = named(&draft.into)?;
    // A request that waits for these lines looks at the merge and tests it. Merging here would go around that.
    let walks = state.store.list_walks(&project_id).await?;
    let waits = |w: &Walk| {
        let is_same = |m: &WalkMerge| m.from == draft.from && m.into == draft.into;
        // Also when it stands at a test that failed, or waits with the end.
        w.current().is_some_and(|at| w.is_in_merge(at)) && w.merge.as_ref().is_some_and(is_same)
    };
    if walks.iter().any(waits) {
        return Err(invalid("A request waits for these lines. Go on there: it looks at the merge and tests it before the branch gets it."));
    }
    require_quiet(&state, &project_id, into.name()).await?;
    let source = source(&named(&draft.from)?, draft.remote.as_deref());
    let seen = (draft.ours.as_str(), draft.theirs.as_str());
    let root = Path::new(&project.root_path);
    Git.merge_decided(root, &source, &into, seen, &draft.decisions)
        .await?;
    Ok(state.store.keep_merge_draft(&project_id, None).await?)
}

/// Forgets a merge that is not ended. Nothing of it was in a branch or a file.
#[tauri::command]
pub async fn merge_drop(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    Ok(state.store.keep_merge_draft(&project_id, None).await?)
}

/// Undoes the last merge into a branch, or into the one that is checked out. The merge is kept under another name.
#[tauri::command]
pub async fn git_undo_merge(
    state: State<'_, AppState>,
    project_id: String,
    commit: String,
    name: Option<String>,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let here = match name {
        Some(name) => Some(name),
        None => Git.folder(root).await?.branch,
    };
    let Some(here) = here.as_deref().and_then(PlanBranch::new) else {
        let why = "No branch is checked out in your folder. Nothing was undone.";
        return Err(GitError::Refused(why.into()).into());
    };
    require_quiet(&state, &project_id, here.name()).await?;
    Ok(Git.undo_merge(root, &here, &commit).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_may_be_a_secret_is_not_told_and_the_others_keep_their_number() {
        let place = |ours: &str| ConflictPlace {
            ours: ours.into(),
            ours_is_there: true,
            theirs_is_there: true,
            ..ConflictPlace::default()
        };
        let file = |path: &str, ours: &str| Conflict {
            path: path.into(),
            is_whole: false,
            parts: vec![Part::Same("a\n".into()), Part::Place(place(ours))],
        };
        let files = [file(".env", "KEY=1\n"), file("a.py", "rate = 2\n")];
        let (numbers, told) = places_to_tell(&files);
        assert_eq!(numbers, [1]);
        assert!(
            told.contains("Place 0, in a.py") && !told.contains("KEY"),
            "{told}"
        );
    }
}
