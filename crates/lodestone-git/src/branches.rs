//! What the user does with branches from the window: look at them, make, merge, push and delete one. Nothing here is
//! reached by a session, nothing is forced, and what does not fit changes nothing.

use std::path::Path;

use crate::command::{failed, git, look, run_for_user, try_git, GitError};
use crate::repo::{commit_at, require_not_checked_out, require_own_repository, worktrees};
use crate::{Git, PlanBranch};

/// Most branches that are looked at, the newest first.
const MOST: usize = 200;

/// Most commits that are named.
const MOST_COMMITS: &str = "--max-count=50";

/// A branch on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBranch {
    /// Its name.
    pub name: String,
    /// Its last commit.
    pub tip: String,
    /// When that was made, in milliseconds.
    pub changed_at: i64,
    /// The user has it checked out in the project's folder.
    pub is_current: bool,
}

/// How a branch stands to the one it goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// Commits that only the branch has.
    pub ahead: u32,
    /// Commits that only the other one has.
    pub behind: u32,
}

fn refused<T>(why: String) -> Result<T, GitError> {
    Err(GitError::Refused(why))
}

impl Git {
    /// The branches of the project, the one that changed last first.
    pub async fn branches(&self, root: &Path) -> Result<Vec<LocalBranch>, GitError> {
        require_own_repository(root).await?;
        let count = format!("--count={MOST}");
        let args = [
            "for-each-ref",
            "--sort=-committerdate",
            &count,
            "--format=%(objectname) %(committerdate:unix) %(HEAD) %(refname:lstrip=2)",
            "refs/heads",
        ];
        let found = look(root, &args).await?;
        if !found.ok {
            return Err(failed(&args, &found));
        }
        let read = |line: &str| {
            let (tip, rest) = line.split_once(' ')?;
            let (time, rest) = rest.split_once(' ')?;
            // The sign is a star or a space.
            let is_current = rest.starts_with('*');
            Some(LocalBranch {
                name: rest.get(2..)?.to_owned(),
                tip: tip.to_owned(),
                changed_at: time.parse::<i64>().ok()? * 1000,
                is_current,
            })
        };
        Ok(found.text().lines().filter_map(read).collect())
    }

    /// Makes a branch that ends where `base` does, and gives that commit. Checks nothing out.
    pub async fn make_branch(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: &PlanBranch,
    ) -> Result<String, GitError> {
        require_own_repository(root).await?;
        let Some(tip) = commit_at(root, &base.full_name()).await? else {
            return refused(format!(
                "There is no branch {} in this project.",
                base.name()
            ));
        };
        let name = branch.full_name();
        if commit_at(root, &name).await?.is_some() {
            return refused(format!("There is a branch {} already.", branch.name()));
        }
        // The empty value at the end: only when there is still no such branch.
        git(root, &["update-ref", &name, &tip, ""]).await?;
        Ok(tip)
    }

    /// Takes a new branch away again, when it still ends where it was made.
    pub async fn unmake_branch(
        &self,
        root: &Path,
        branch: &PlanBranch,
        tip: &str,
    ) -> Result<(), GitError> {
        git(root, &["update-ref", "-d", &branch.full_name(), tip]).await?;
        Ok(())
    }

    /// How many commits a branch has that `base` has not, and the other way round.
    pub async fn standing(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: &PlanBranch,
    ) -> Result<Standing, GitError> {
        let range = format!("{}...{}", base.full_name(), branch.full_name());
        let args = ["rev-list", "--left-right", "--count", &range];
        let output = look(root, &args).await?;
        let line = output.line();
        let mut counts = line.split_whitespace().map(str::parse::<u32>);
        match (output.ok, counts.next(), counts.next()) {
            (true, Some(Ok(behind)), Some(Ok(ahead))) => Ok(Standing { ahead, behind }),
            _ => Err(failed(&args, &output)),
        }
    }

    /// The first lines of the commits that only the branch has, the oldest first. `base` is meant as the remote has it, when
    /// it is there: the branch on this computer can be old.
    pub async fn subjects(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: &PlanBranch,
    ) -> Result<Vec<String>, GitError> {
        let remote = self.remote(root).await?.map(|(name, _)| name);
        let name = base.name();
        let Some(base) = self.as_shared(root, remote.as_deref(), name).await? else {
            return refused(format!("There is no branch {name} in this project."));
        };
        let range = format!("{base}..{}", branch.full_name());
        let args = [
            "log",
            "--reverse",
            "--no-merges",
            MOST_COMMITS,
            "--format=%s",
            &range,
        ];
        let text = git(root, &args).await?.text();
        Ok(text.lines().map(str::to_owned).collect())
    }

    /// Merges a branch into `base`, and gives the commit that `base` ends with then. All of it is tried out without
    /// touching anything first. Changes nothing when the two do not fit together, when the user has unsaved changes in
    /// a folder with `base`, or when `base` moved meanwhile.
    pub async fn merge_into(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: &PlanBranch,
    ) -> Result<String, GitError> {
        require_own_repository(root).await?;
        let (from, to) = (branch.full_name(), base.full_name());
        let Some(tip) = commit_at(root, &from).await? else {
            return refused(format!("There is no branch {} any more.", branch.name()));
        };
        let Some(old) = commit_at(root, &to).await? else {
            return refused(format!(
                "There is no branch {} in this project.",
                base.name()
            ));
        };
        if self.is_in(root, &tip, &old).await? {
            return Ok(old);
        }
        let open = worktrees(root).await?;
        let open = open.into_iter().find(|w| w.branch.as_ref() == Some(&to));
        if let Some(folder) = &open {
            if !folder.is_at(root) {
                return Err(GitError::CheckedOut {
                    branch: base.name().to_owned(),
                    path: folder.path.clone(),
                });
            }
            require_clean(root, base).await?;
        }
        let new = match self.is_in(root, &old, &tip).await? {
            true => tip,
            false => merged(root, branch, base, &old, &tip).await?,
        };
        if open.is_some() {
            // Moves the branch and the files together, and refuses when a new file of the user is in the way.
            let args = ["merge", "--ff-only", "--quiet", "--no-autostash", &new];
            let output = try_git(root, &args, "").await?;
            if !output.ok {
                return refused(format!(
                    "Git did not merge it, and nothing changed. {}",
                    output.said()
                ));
            }
            return Ok(new);
        }
        // Git moves the branch only when it still ends there.
        let moved = try_git(root, &["update-ref", &to, &new, &old], "").await?;
        match moved.ok {
            true => Ok(new),
            false => Err(GitError::MovedOn {
                branch: base.name().to_owned(),
            }),
        }
    }

    /// Deletes a branch. Its last commit keeps a name below `refs/lodestone/left`, so nothing is lost.
    pub async fn delete_branch(&self, root: &Path, branch: &PlanBranch) -> Result<(), GitError> {
        require_not_checked_out(root, branch).await?;
        let name = branch.full_name();
        let Some(tip) = commit_at(root, &name).await? else {
            return Ok(());
        };
        let kept = format!("refs/lodestone/left/branches/{}/{tip}", branch.name());
        git(root, &["update-ref", &kept, &tip]).await?;
        git(root, &["update-ref", "-d", &name, &tip]).await?;
        Ok(())
    }

    /// The remote that a branch is pushed to, by name and address: `origin`, or the only one.
    pub async fn remote(&self, root: &Path) -> Result<Option<(String, String)>, GitError> {
        let names = git(root, &["remote"]).await?.text();
        let names: Vec<&str> = names.lines().collect();
        let name = match names.contains(&"origin") {
            true => "origin",
            false => match names.as_slice() {
                [only] => only,
                _ => return Ok(None),
            },
        };
        let address = git(root, &["remote", "get-url", "--push", name])
            .await?
            .line();
        Ok(Some((name.to_owned(), address)))
    }

    /// Pushes one branch under its own name. The user's own hook before a push counts. Never forced: git refuses when the other side has something else.
    pub async fn push(
        &self,
        root: &Path,
        remote: &str,
        branch: &PlanBranch,
    ) -> Result<(), GitError> {
        let name = branch.full_name();
        let what = format!("{name}:{name}");
        let args = [
            "push",
            "--quiet",
            "--no-force",
            "--no-follow-tags",
            "--set-upstream",
            "--",
            remote,
            &what,
        ];
        let output = run_for_user(root, &args, b"").await?;
        match output.ok {
            true => Ok(()),
            false => Err(failed(&args, &output)),
        }
    }
}

/// Refuses while the user's folder has changes that are not committed, or is in the middle of something.
async fn require_clean(root: &Path, base: &PlanBranch) -> Result<(), GitError> {
    let sparse = ["config", "--bool", "core.sparseCheckout"];
    if try_git(root, &sparse, "").await?.line() == "true" {
        return refused(format!(
            "Your folder has only a part of the project checked out. Merge into {} there yourself.",
            base.name()
        ));
    }
    let args = [
        "status",
        "--porcelain",
        "--untracked-files=no",
        "--ignore-submodules=none",
    ];
    if !git(root, &args).await?.stdout.is_empty() {
        return refused(format!(
            "Your folder has changes in {} that are not committed. Commit or stash them, then merge again. Nothing changed.",
            base.name()
        ));
    }
    Ok(())
}

/// Makes the commit that joins two branches, without a folder and without moving a branch.
async fn merged(
    root: &Path,
    branch: &PlanBranch,
    base: &PlanBranch,
    old: &str,
    tip: &str,
) -> Result<String, GitError> {
    let args = [
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        "-z",
        old,
        tip,
    ];
    let output = try_git(root, &args, "").await?;
    let mut parts = output.parts().into_iter();
    let tree = parts.next();
    if !output.ok {
        let files: Vec<String> = parts.collect();
        if files.is_empty() {
            return Err(failed(&args, &output));
        }
        return refused(format!(
            "{} and {} changed the same lines of {}. Nothing was merged. Merge {} into the branch yourself, or ask for that in a new request on this branch.",
            branch.name(),
            base.name(),
            files.join(", "),
            base.name()
        ));
    }
    let tree = tree.unwrap_or_default();
    let message = format!("Merge branch '{}'", branch.name());
    let args = ["commit-tree", &tree, "-p", old, "-p", tip, "-m", &message];
    Ok(git(root, &args).await?.line())
}
