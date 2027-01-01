//! The user's own folder in git: how it stands, what is not committed, and the commit, the push and the target that the user
//! clicks. Only the window reaches these commands. No session can.

use std::path::Path;

use lodestone_context::secrets::is_secret;
use lodestone_domain::facts::{ProjectFacts, QuotedRule};
use lodestone_domain::{Fact, Finish, GitNow, GitWords, NextStep};
use lodestone_git::{Change, ChangeKind, Git, GitError, PlanBranch};
use lodestone_orchestrator::facts::{style, text_in, Facts};
use serde::Serialize;
use tauri::State;

use super::branches::{invalid, named, planner, require_quiet, require_trust, words};
use super::task::{shorten, MAX_PATCH};
use crate::error::AppResult;
use crate::state::AppState;

/// Most of a change that is told for a message.
const MAX_TOLD: usize = 20_000;

/// Endings of a file that shows which settings there are, without their values. It is made to be committed.
const EXAMPLES: [&str; 4] = [".example", ".sample", ".template", ".dist"];

/// A file that is not committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ChangedFile {
    /// Its path in the project.
    pub path: String,
    /// Git does not know it yet.
    pub is_new: bool,
    /// It is gone.
    pub is_deleted: bool,
    /// It is a repository of its own, and cannot be committed here.
    pub is_repository: bool,
    /// It is new and may hold secrets, by its name. It only goes into a commit when the user says so.
    pub may_hold_secrets: bool,
}

/// Whether a commit would bring a file into git that may hold secrets. What git has already is no matter of this commit.
fn may_hold_secrets(file: &Change) -> bool {
    let name = file.path.to_lowercase();
    file.kind == ChangeKind::Added
        && !file.is_repository
        && is_secret(&file.path)
        && !EXAMPLES.iter().any(|end| name.ends_with(end))
}

/// What is not committed in the user's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct GitLook {
    /// The files.
    pub files: Vec<ChangedFile>,
    /// All of it as a patch.
    pub patch: String,
    /// The end of the patch is missing, because it is too long to show.
    pub cut: bool,
    /// Names what was shown, for the commit.
    pub stamp: String,
    /// First lines of the last commits, as an example of their style.
    pub style: Vec<String>,
}

/// How the user's folder stands in git, and what fits next.
#[tauri::command]
pub async fn git_now(state: State<'_, AppState>, project_id: String) -> AppResult<GitNow> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let folder = Git.folder(root).await?;
    if let Err(e) = state.work.follow_folder(&project_id, None).await {
        tracing::debug!(error = %e, "the work did not follow the folder");
    }
    let facts = Facts::read(&state.store, &project).await?;
    let remote = facts.remote.as_deref();
    let branch = folder.branch.as_deref();
    let shared = branch.is_some_and(|b| facts.is_shared(b));
    let target = branch.filter(|_| !shared).and_then(|b| facts.target_of(b));
    let mut now = GitNow {
        branch: folder.branch.clone(),
        is_shared: shared,
        finish: facts.finish(root, branch, target.as_ref()).await?,
        targets: facts
            .branches
            .iter()
            .filter(|b| Some(b.as_str()) != branch)
            .cloned()
            .collect(),
        target,
        changed: folder.changed,
        remote: remote.map(str::to_owned),
        unpushed: 0,
        incoming: 0,
        ahead: None,
        behind: None,
        target_unpushed: 0,
        middle: folder.middle.map(str::to_owned),
        pr_url: None,
        pr_state: None,
        undoable: Git.undoable(root).await?,
        undoable_merge: match branch.and_then(PlanBranch::new) {
            Some(own) => Git.undoable_merge(root, &own).await?,
            None => None,
        },
        next: NextStep::Nothing,
        beside: NextStep::Nothing,
    };
    if let Some(remote) = remote {
        (now.unpushed, now.incoming) = beside_remote(root, remote, branch, "HEAD").await?;
    }
    if let Some(target) = &now.target {
        let name = target.value.as_str();
        // A merge goes to the branch of this computer, and a pull request to that of the remote.
        let on = remote.filter(|_| now.finish.value != Finish::Merge);
        let mut there = Git.as_shared(root, on, name).await?;
        if there.is_none() {
            there = Git.as_shared(root, remote, name).await?;
        }
        // Merged here without a pull request: what is left is the push of the target.
        let here = Git.as_shared(root, None, name).await?;
        if let Some(here) = here.filter(|h| Some(h) != there.as_ref()) {
            let is_merged = Git.count(root, "HEAD", &[&here]).await? == 0;
            let is_there = match &there {
                Some(there) => Git.count(root, "HEAD", &[there]).await? == 0,
                None => false,
            };
            if is_merged && !is_there {
                now.finish = Fact::new(Finish::Merge, "you merged it on this computer");
                there = Some(here);
            }
        }
        if let Some(there) = there {
            now.ahead = Some(Git.count(root, "HEAD", &[&there]).await?);
            // "Bring in" takes the target where it is newest, so what is new counts there too.
            let mut behind = 0;
            for on in [remote, None] {
                if let Some(newest) = Git.as_shared(root, on, name).await? {
                    behind = behind.max(Git.count(root, &newest, &["HEAD"]).await?);
                }
            }
            now.behind = Some(behind);
            if let (Some(remote), true) = (remote, there.starts_with("refs/heads/")) {
                now.target_unpushed = beside_remote(root, remote, Some(name), &there).await?.0;
            }
        }
    }
    if let Some(branch) = branch {
        let known = state.store.known_branches(&project_id).await?;
        if let Some(about) = known.into_iter().find(|k| k.name == branch) {
            (now.pr_url, now.pr_state) = (about.pr_url, about.pr_state);
        }
    }
    (now.next, now.beside) = (now.next_step(), now.step_of_commits());
    Ok(now)
}

/// How many commits of `here` the remote does not have, and how many of its branch with this name are not here.
pub(super) async fn beside_remote(
    root: &Path,
    remote: &str,
    name: Option<&str>,
    here: &str,
) -> Result<(u32, u32), GitError> {
    let there = format!("refs/remotes/{remote}/");
    if let Some(name) = name {
        let own = Git.as_shared(root, Some(remote), name).await?;
        if let Some(own) = own.filter(|full| full.starts_with(&there)) {
            let unpushed = Git.count(root, here, &[&own]).await?;
            return Ok((unpushed, Git.count(root, &own, &[here]).await?));
        }
    }
    // It was never pushed: what counts is what no branch of the remote has.
    let all = format!("--remotes={remote}");
    Ok((Git.count(root, here, &[&all]).await?, 0))
}

/// What is not committed in the user's folder.
#[tauri::command]
pub async fn git_look(state: State<'_, AppState>, project_id: String) -> AppResult<GitLook> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let look = Git.look_at_folder(root).await?;
    let shown = shorten(look.patch, MAX_PATCH);
    let files = look.files.into_iter().map(|f| ChangedFile {
        is_new: f.kind == ChangeKind::Added,
        is_deleted: f.kind == ChangeKind::Deleted,
        is_repository: f.is_repository,
        may_hold_secrets: may_hold_secrets(&f),
        path: f.path,
    });
    Ok(GitLook {
        files: files.collect(),
        patch: shown.patch,
        cut: shown.cut,
        stamp: look.stamp,
        style: style(root).await?,
    })
}

/// Commits the chosen files as they were shown, and gives the commit. A new file that may hold secrets is refused, unless
/// `known_secrets` names it: the user was told and wants it in.
#[tauri::command]
pub async fn git_commit(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
    message: String,
    stamp: String,
    known_secrets: Vec<String>,
) -> AppResult<String> {
    let project = state.store.get_project(&project_id).await?;
    require_trust(&project)?;
    let root = Path::new(&project.root_path);
    let is_untold = |p: &&String| is_secret(p) && !known_secrets.contains(p);
    let untold: Vec<&String> = paths.iter().filter(is_untold).collect();
    if !untold.is_empty() {
        let look = Git.look_at_folder(root).await?;
        let mut files = look.files.iter().filter(|f| untold.contains(&&f.path));
        if let Some(file) = files.find(|f| may_hold_secrets(f)) {
            return Err(invalid(format!(
                "{} may hold secrets, and nobody said that it belongs in git. Tick it under Code if it does. Nothing was committed.",
                file.path
            )));
        }
    }
    Ok(Git.commit_files(root, &paths, &message, &stamp).await?)
}

/// Lets Claude Code write the message for a commit of these files, in the style of the last ones. It is told nothing of files
/// that may hold secrets.
#[tauri::command]
pub async fn git_commit_words(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
) -> AppResult<GitWords> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let look = Git.look_at_folder(root).await?;
    let is_told = |part: &&str| {
        let named = |p: &&String| {
            part.lines()
                .next()
                .is_some_and(|l| l.ends_with(&format!(" b/{p}")))
        };
        paths.iter().find(named).is_some_and(|p| !is_secret(p))
    };
    let parts = look.patch.split("diff --git ").filter(is_told);
    let change: String = parts.map(|p| format!("diff --git {p}")).collect();
    let change: String = change.chars().take(MAX_TOLD).collect();
    let work = format!(
        "The last commits:\n{}\n\nFiles:\n{}\n\nThe change:\n{change}",
        style(root).await?.join("\n"),
        paths.join("\n")
    );
    words(&state, &project, "the message of a commit", &work).await
}

/// Takes the last commit back. Its changes stay in the folder.
#[tauri::command]
pub async fn git_undo_commit(
    state: State<'_, AppState>,
    project_id: String,
    commit: String,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    Ok(Git
        .undo_commit(Path::new(&project.root_path), &commit)
        .await?)
}

/// Pushes a branch under its own name. Never forced.
#[tauri::command]
pub async fn git_push(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    require_trust(&project)?;
    require_quiet(&state, &project_id, &name).await?;
    let root = Path::new(&project.root_path);
    let Some((remote, _)) = Git.remote(root).await? else {
        return Err(invalid(
            "This project has no remote to push to, or several without one named origin.",
        ));
    };
    Ok(Git.push(root, &remote, &named(&name)?).await?)
}

/// Keeps where the work of a branch goes.
#[tauri::command]
pub async fn git_target(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    target: String,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    if name == target {
        return Err(invalid(
            "The work of a branch cannot go into the branch itself.",
        ));
    }
    named(&target)?;
    Ok(state
        .store
        .choose_target(&project.id, &name, &target)
        .await?)
}

/// Everything that is known about how a project works with git, and where that is from.
#[tauri::command]
pub async fn git_facts(state: State<'_, AppState>, project_id: String) -> AppResult<ProjectFacts> {
    let project = state.store.get_project(&project_id).await?;
    let facts = Facts::read(&state.store, &project).await?;
    Ok(facts.all(Path::new(&project.root_path)).await?)
}

/// Lets Claude Code look for the rules for git in the files of a project. Each comes with the line that says it, and nothing is
/// kept: the user takes what is right.
#[tauri::command]
pub async fn git_rules(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<QuotedRule>> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let facts = Facts::read(&state.store, &project).await?.all(root).await?;
    let texts = facts.rule_files.into_iter().filter_map(|file| {
        let text = text_in(root, &file)?;
        Some((file, text.chars().take(MAX_TOLD).collect::<String>()))
    });
    let texts: Vec<_> = texts.collect();
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let planner = planner(&state).await?;
    let answer = planner.rules_in(&project, &texts, |_| {}).await?;
    Ok(answer.rules)
}
