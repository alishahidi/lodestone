//! What the user does with branches from the window: look at them, make, push and delete one. Nothing here is
//! reached by a session, nothing is forced, and what does not fit changes nothing.

use std::path::Path;

use crate::command::{failed, git, look, run_for_user, GitError};
use crate::repo::{commit_at, require_not_checked_out, require_own_repository};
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

/// The branches with a name below `place`, which has so many parts.
async fn branches_below(
    root: &Path,
    place: &str,
    parts: usize,
) -> Result<Vec<LocalBranch>, GitError> {
    let count = format!("--count={MOST}");
    let format =
        format!("--format=%(objectname) %(committerdate:unix) %(HEAD) %(refname:lstrip={parts})");
    let args = [
        "for-each-ref",
        "--sort=-committerdate",
        &count,
        &format,
        place,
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

impl Git {
    /// The branches of the project, the one that changed last first.
    pub async fn branches(&self, root: &Path) -> Result<Vec<LocalBranch>, GitError> {
        require_own_repository(root).await?;
        branches_below(root, "refs/heads", 2).await
    }

    /// The branches as a remote had them when it was asked last, the one that changed last first.
    pub async fn branches_of(
        &self,
        root: &Path,
        remote: &str,
    ) -> Result<Vec<LocalBranch>, GitError> {
        let below = format!("refs/remotes/{remote}");
        let parts = 2 + remote.split('/').count();
        let mut all = branches_below(root, &below, parts).await?;
        all.retain(|b| b.name != "HEAD");
        Ok(all)
    }

    /// Brings a branch that is not checked out to where the remote has it, when nothing of this computer is lost by it.
    /// Does nothing when the remote has nothing newer.
    pub async fn forward_branch(
        &self,
        root: &Path,
        remote: &str,
        branch: &PlanBranch,
    ) -> Result<(), GitError> {
        let name = branch.full_name();
        let there = format!("refs/remotes/{remote}/{}", branch.name());
        let ends = (
            commit_at(root, &name).await?,
            commit_at(root, &there).await?,
        );
        let (Some(old), Some(new)) = ends else {
            return Ok(());
        };
        if self.is_in(root, &new, &old).await? {
            return Ok(());
        }
        if !self.is_in(root, &old, &new).await? {
            return refused(format!(
                "{remote} and this computer have different commits of {}. Nothing was changed.",
                branch.name()
            ));
        }
        require_not_checked_out(root, branch).await?;
        git(root, &["update-ref", &name, &new, &old]).await?;
        Ok(())
    }

    /// Gives a branch another name. The remote keeps the old one until somebody pushes and deletes there.
    pub async fn rename_branch(
        &self,
        root: &Path,
        branch: &PlanBranch,
        to: &PlanBranch,
    ) -> Result<(), GitError> {
        require_own_repository(root).await?;
        if commit_at(root, &to.full_name()).await?.is_some() {
            return refused(format!("There is a branch {} already.", to.name()));
        }
        git(root, &["branch", "-m", branch.name(), to.name()]).await?;
        Ok(())
    }

    /// The merge by which a branch got everything of another commit: where the branch was before, and the merge itself. `None`
    /// when it came in another way, or too long ago.
    pub async fn brought_by(
        &self,
        root: &Path,
        theirs: &str,
        into: &PlanBranch,
    ) -> Result<Option<(String, String)>, GitError> {
        let name = into.full_name();
        let args = [
            "rev-list",
            "--first-parent",
            "--merges",
            MOST_COMMITS,
            &name,
        ];
        let all = git(root, &args).await?.text();
        for merge in all.lines() {
            let before = format!("{merge}^1");
            if !self.is_in(root, theirs, merge).await? {
                break;
            }
            if !self.is_in(root, theirs, &before).await? {
                // The branch can also have become the other one, and then its newest merge brought something else.
                if !self.is_in(root, theirs, &format!("{merge}^2")).await? {
                    break;
                }
                let before = commit_at(root, &before).await?;
                return Ok(before.map(|b| (b, merge.to_owned())));
            }
        }
        Ok(None)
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
