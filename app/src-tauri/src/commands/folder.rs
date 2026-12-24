//! The user's own folder in git: how it stands, what is not committed, and the commit, the push and the target that the user
//! clicks. Only the window reaches these commands. No session can.

use std::path::Path;

use lodestone_context::secrets::is_secret;
use lodestone_domain::branches::is_shared;
use lodestone_domain::git_now::{usual_finish, usual_target};
use lodestone_domain::{BranchSettings, Fact, Finish, GitNow, GitWords, NextStep, Project};
use lodestone_git::{ChangeKind, Git, GitError};
use serde::Serialize;
use tauri::State;

use super::branches::{invalid, named, require_quiet, require_trust, tool_for, words};
use super::task::{shorten, MAX_PATCH};
use crate::error::AppResult;
use crate::state::AppState;

/// How many commits are read to see how a project works.
const READ: &str = "--max-count=200";

/// Most of a change that is told for a message.
const MAX_TOLD: usize = 20_000;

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
    let remote = Git.remote(root).await?;
    let address = remote.as_ref().map(|(_, address)| address.as_str());
    let remote = remote.as_ref().map(|(name, _)| name.as_str());
    let facts = Facts::read(&state, &project, remote, address).await?;
    let branch = folder.branch.as_deref();
    let shared = branch.is_some_and(|b| facts.is_shared(b));
    let target = branch.filter(|_| !shared).and_then(|b| facts.target_of(b));
    let mut now = GitNow {
        branch: folder.branch.clone(),
        is_shared: shared,
        finish: facts.finish(root, target.as_ref()).await?,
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
            now.behind = Some(Git.count(root, &there, &["HEAD"]).await?);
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
async fn beside_remote(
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

/// What git says about how a project works.
struct Facts<'a> {
    settings: &'a BranchSettings,
    remote: Option<&'a str>,
    /// The remote is at a host with pull requests.
    has_requests: bool,
    /// The branch that the remote calls its main one.
    main: Option<String>,
    /// Where earlier work went.
    usual: Option<Fact<String>>,
    /// The targets that the user chose, the newest first.
    chosen: Vec<(String, String)>,
    /// Every branch, here and on the remote.
    branches: Vec<String>,
}

impl<'a> Facts<'a> {
    async fn read(
        state: &AppState,
        project: &'a Project,
        remote: Option<&'a str>,
        address: Option<&str>,
    ) -> AppResult<Self> {
        let root = Path::new(&project.root_path);
        let main = match remote {
            Some(remote) => Git.remote_main(root, remote).await?,
            None => None,
        };
        let merges = ["--merges", READ, "--branches", "--remotes"];
        let merges = Git.messages(root, &merges).await?;
        let mut branches = match remote {
            Some(remote) => Git.remote_branches(root, remote).await?,
            None => Vec::new(),
        };
        for own in Git.branches(root).await? {
            if !branches.contains(&own.name) {
                branches.push(own.name);
            }
        }
        // The shared ones are looked for most often.
        branches.sort_by_key(|b| !is_shared(b) && Some(b) != main.as_ref());
        let usual = usual_target(&merges, main.as_deref()).filter(|t| branches.contains(&t.value));
        Ok(Self {
            settings: &project.settings.branches,
            remote,
            has_requests: address.and_then(tool_for).is_some(),
            main,
            usual,
            chosen: state.store.chosen_targets(&project.id).await?,
            branches,
        })
    }

    /// Whether the team shares a branch: by its name, as the main branch, or because work goes into it.
    fn is_shared(&self, name: &str) -> bool {
        is_shared(name)
            || self.main.as_deref() == Some(name)
            || self.usual.as_ref().is_some_and(|t| t.value == name)
            || self.chosen.iter().any(|(_, target)| target == name)
    }

    /// Where the work of a branch goes. What the user said comes first, and nobody guesses.
    fn target_of(&self, branch: &str) -> Option<Fact<String>> {
        let own = self.chosen.iter().find(|(name, _)| name == branch);
        let own = own.map(|(_, target)| Fact::new(target.clone(), "you chose it"));
        let last = self.chosen.first();
        let last =
            last.map(|(_, target)| Fact::new(target.clone(), "you chose it for your last branch"));
        let main = self.main.clone();
        let main = main.map(|m| {
            Fact::new(
                m,
                format!("the main branch of {}", self.remote.unwrap_or("the remote")),
            )
        });
        let all = [own, last, self.usual.clone(), main];
        let fits = |t: &Fact<String>| t.value != branch && self.branches.contains(&t.value);
        all.into_iter().flatten().find(fits)
    }

    /// How work gets to its target.
    async fn finish(&self, root: &Path, target: Option<&Fact<String>>) -> AppResult<Fact<Finish>> {
        if *self.settings != BranchSettings::default() {
            return Ok(Fact::new(self.settings.finish, "your settings"));
        }
        if self.remote.is_none() {
            return Ok(Fact::new(Finish::Merge, "there is no remote"));
        }
        if let Some(target) = target {
            if let Some(there) = Git.as_shared(root, self.remote, &target.value).await? {
                let last = Git
                    .messages(root, &["--first-parent", READ, &there])
                    .await?;
                if let Some(seen) = usual_finish(&last) {
                    return Ok(seen);
                }
            }
        }
        Ok(match self.has_requests {
            true => Fact::new(Finish::PullRequest, "the remote has pull requests"),
            false => Fact::new(Finish::Merge, "no pull request was found"),
        })
    }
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

/// First lines of the last commits that somebody wrote.
async fn style(root: &Path) -> AppResult<Vec<String>> {
    let last = Git
        .messages(root, &["--no-merges", "--max-count=5", "HEAD"])
        .await?;
    let first = last.iter().filter_map(|m| m.lines().next());
    Ok(first.map(str::to_owned).collect())
}

/// Commits the chosen files as they were shown, and gives the commit.
#[tauri::command]
pub async fn git_commit(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
    message: String,
    stamp: String,
) -> AppResult<String> {
    let project = state.store.get_project(&project_id).await?;
    require_trust(&project)?;
    let root = Path::new(&project.root_path);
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
