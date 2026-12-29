//! The user's own folder: what is not committed there, and the commit that they click. Looking changes nothing, not even the
//! index, and a commit takes only the files that were shown.

use std::collections::BTreeSet;
use std::path::Path;

use crate::command::{failed, git, look, run_for_user, try_git, GitError};
use crate::repo::{add, cached, changes, commit_at, patch, require_own_repository, PATCH};
use crate::snapshot::Look;
use crate::{Change, Git, PlanBranch, Worktree};

/// What git is in the middle of, by the file that says so.
const MIDDLE: [(&str, &str); 5] = [
    ("MERGE_HEAD", "a merge"),
    ("rebase-merge", "a rebase"),
    ("rebase-apply", "a rebase"),
    ("CHERRY_PICK_HEAD", "a cherry-pick"),
    ("REVERT_HEAD", "a revert"),
];

/// How the user's folder is now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Folder {
    /// The branch that is checked out. `None` when it is a commit without a branch.
    pub branch: Option<String>,
    /// Files that are not committed, with new ones.
    pub changed: u32,
    /// What git is in the middle of, such as "a merge".
    pub middle: Option<&'static str>,
}

/// What is not committed in the user's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderLook {
    /// The files, with new ones, but without ignored ones.
    pub files: Vec<Change>,
    /// The same as a patch.
    pub patch: String,
    /// What the folder held then. A commit names it, so that nothing is committed that was not shown.
    pub stamp: String,
}

fn refused<T>(why: impl Into<String>) -> Result<T, GitError> {
    Err(GitError::Refused(why.into()))
}

/// The folder in the form of a worktree, compared with its last commit.
async fn as_tree(root: &Path) -> Result<Worktree, GitError> {
    require_own_repository(root).await?;
    let head = commit_at(root, "HEAD").await?.ok_or(GitError::NoCommit)?;
    Ok(Worktree {
        path: root.to_owned(),
        base: head,
    })
}

async fn middle(root: &Path) -> Result<Option<&'static str>, GitError> {
    let mut args = vec!["rev-parse"];
    for (file, _) in MIDDLE {
        args.extend(["--git-path", file]);
    }
    let places = git(root, &args).await?.text();
    let mut found = places.lines().zip(MIDDLE);
    Ok(found
        .find(|(place, _)| root.join(place).exists())
        .map(|(_, (_, what))| what))
}

impl Git {
    /// How the user's folder is now. A small question, for a line that is always on the screen.
    pub async fn folder(&self, root: &Path) -> Result<Folder, GitError> {
        require_own_repository(root).await?;
        let args = [
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ];
        let said = look(root, &args).await?;
        if !said.ok {
            return Err(failed(&args, &said));
        }
        let mut folder = Folder {
            middle: middle(root).await?,
            ..Folder::default()
        };
        for part in said.parts() {
            if let Some(name) = part.strip_prefix("# branch.head ") {
                folder.branch = (name != "(detached)").then(|| name.to_owned());
            } else if !part.starts_with('#') {
                folder.changed += 1;
            }
        }
        Ok(folder)
    }

    /// What is not committed in the user's folder, to look at.
    pub async fn look_at_folder(&self, root: &Path) -> Result<FolderLook, GitError> {
        let tree = as_tree(root).await?;
        let look = Look::at(&tree).await?;
        add(root, &look.env()).await?;
        let raw = [
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-renames",
            "--ignore-submodules=none",
            &tree.base,
        ];
        let found = crate::command::git_with(root, &raw, &look.env()).await?;
        Ok(FolderLook {
            files: changes(&found),
            patch: patch(root, &cached(&tree), &look.env()).await?,
            stamp: look.tree(&tree).await?,
        })
    }

    /// What the user's folder holds now, as a commit on no branch: with new files, but without ignored ones. It is the last commit
    /// itself when nothing was changed. The folder and its index stay as they are.
    pub async fn commit_of_folder(&self, root: &Path) -> Result<String, GitError> {
        let tree = as_tree(root).await?;
        let look = Look::at(&tree).await?;
        add(root, &look.env()).await?;
        let state = look.tree(&tree).await?;
        let last = format!("{}^{{tree}}", tree.base);
        if git(root, &["rev-parse", &last]).await?.line() == state {
            return Ok(tree.base);
        }
        let message = "The files of the folder, to test them";
        let args = ["commit-tree", &state, "-p", &tree.base, "-m", message];
        Ok(git(root, &args).await?.line())
    }

    /// Commits these files of the user's folder as they were in the look with this `stamp`, and gives the commit. What the user
    /// staged besides them stays staged. When it fails, for example by the user's own hook, nothing is committed.
    pub async fn commit_files(
        &self,
        root: &Path,
        paths: &[String],
        message: &str,
        stamp: &str,
    ) -> Result<String, GitError> {
        if paths.is_empty() || message.trim().is_empty() {
            return refused("A commit needs a message and at least one file.");
        }
        let folder = self.folder(root).await?;
        if let Some(what) = folder.middle {
            return refused(format!(
                "Your folder is in the middle of {what}. End it there first. Nothing was committed."
            ));
        }
        if folder.branch.is_none() {
            return refused(
                "No branch is checked out in your folder, so a commit would be hard to find again. Switch to a branch first.",
            );
        }
        let now = self.look_at_folder(root).await?;
        let args = ["diff-tree", "-r", "-z", "--name-only", stamp, &now.stamp];
        let moved: BTreeSet<String> = git(root, &args).await?.parts().into_iter().collect();
        let known = |p: &String| now.files.iter().any(|f| f.path == *p);
        if let Some(path) = paths.iter().find(|p| moved.contains(*p) || !known(p)) {
            return refused(format!(
                "{path} changed since you looked at it. Look at it again, then commit. Nothing was committed."
            ));
        }
        let listed = paths.join("\0");
        // Git commits only files that it knows. New ones are announced, without what is in them.
        let args = ["ls-files", "-z"];
        let tracked: BTreeSet<String> = git(root, &args).await?.parts().into_iter().collect();
        let is_new = |p: &&String| root.join(p).symlink_metadata().is_ok() && !tracked.contains(*p);
        let new: Vec<&str> = paths.iter().filter(is_new).map(String::as_str).collect();
        let new = new.join("\0");
        let from_input = ["--pathspec-from-file=-", "--pathspec-file-nul"];
        if !new.is_empty() {
            let args = [&["add", "--intent-to-add"][..], &from_input].concat();
            let output = run_for_user(root, &args, new.as_bytes()).await?;
            if !output.ok {
                return Err(failed(&args, &output));
            }
        }
        let message = format!("--message={}", message.trim());
        let args = [&["commit", "--quiet", "--only", &message][..], &from_input].concat();
        let done = run_for_user(root, &args, listed.as_bytes()).await;
        let problem = match done {
            Ok(output) if output.ok => {
                let head = commit_at(root, "HEAD").await?;
                return head.ok_or(GitError::NoCommit);
            }
            // A hook often says on the usual output what is wrong.
            Ok(output) => refused(format!(
                "Git did not commit it. {}",
                [output.said(), output.text().trim()].join("\n").trim()
            )),
            Err(e) => Err(e),
        };
        if !new.is_empty() {
            let args = [&["reset", "--quiet"][..], &from_input].concat();
            if let Err(e) = run_for_user(root, &args, new.as_bytes()).await {
                tracing::warn!(error = %e, "a new file stays announced to git");
            }
        }
        problem
    }

    /// Checks a branch out in the user's folder, and makes it from `from` first when that is given. What is not committed comes
    /// along. When it would be lost, git refuses and nothing changes.
    pub async fn switch(
        &self,
        root: &Path,
        branch: &PlanBranch,
        from: Option<&PlanBranch>,
    ) -> Result<(), GitError> {
        if let Some(what) = self.folder(root).await?.middle {
            return refused(format!(
                "Your folder is in the middle of {what}. End it there first."
            ));
        }
        let mut args = vec!["switch", "--quiet", "--no-guess", "--no-overwrite-ignore"];
        if from.is_some() {
            args.push("--create");
        }
        args.push(branch.name());
        args.extend(from.map(PlanBranch::name));
        let done = run_for_user(root, &args, b"").await?;
        if done.ok {
            return Ok(());
        }
        refused(format!(
            "Your folder stays where it is, because git does not switch to {}. {}",
            branch.name(),
            done.said()
        ))
    }

    /// The last commit of the branch that is checked out, when it can be taken back: nobody else has it, and it is no merge.
    pub async fn undoable(&self, root: &Path) -> Result<Option<String>, GitError> {
        let line = git(root, &["rev-list", "--parents", "--max-count=1", "HEAD"])
            .await?
            .line();
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [commit, _] = parts.as_slice() else {
            return Ok(None);
        };
        let args = [
            "for-each-ref",
            "--count=1",
            "--contains",
            commit,
            "refs/remotes",
        ];
        let shared = look(root, &args).await?;
        Ok((shared.ok && shared.stdout.is_empty()).then(|| (*commit).to_owned()))
    }

    /// Takes the last commit of the checked out branch back. Its changes stay in the folder, and the commit keeps a name.
    pub async fn undo_commit(&self, root: &Path, commit: &str) -> Result<(), GitError> {
        let folder = self.folder(root).await?;
        let Some(branch) = folder.branch.filter(|_| folder.middle.is_none()) else {
            return refused("Your folder is not on a branch, or in the middle of something. Nothing was undone.");
        };
        if self.undoable(root).await?.as_deref() != Some(commit) {
            return refused("That commit is not the last one any more, or it was pushed already. Nothing was undone.");
        }
        let kept = format!("refs/lodestone/left/commits/{commit}");
        git(root, &["update-ref", &kept, commit]).await?;
        let name = format!("refs/heads/{branch}");
        let before = format!("{commit}^");
        let moved = try_git(root, &["update-ref", &name, &before, commit], "").await?;
        match moved.ok {
            true => Ok(()),
            false => Err(GitError::MovedOn { branch }),
        }
    }

    /// The names of the branches that this remote had when git asked it last.
    pub async fn remote_branches(
        &self,
        root: &Path,
        remote: &str,
    ) -> Result<Vec<String>, GitError> {
        let below = format!("refs/remotes/{remote}/");
        let args = [
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)",
            &below,
        ];
        let names = git(root, &args).await?.text();
        let names = names.lines().filter_map(|n| n.strip_prefix(&below));
        Ok(names.filter(|n| *n != "HEAD").map(str::to_owned).collect())
    }

    /// The branch that this remote calls its main one, if git was told.
    pub async fn remote_main(&self, root: &Path, remote: &str) -> Result<Option<String>, GitError> {
        let head = format!("refs/remotes/{remote}/HEAD");
        let said = look(root, &["symbolic-ref", "--quiet", &head]).await?;
        let name = said.line();
        let name = name.strip_prefix(&format!("refs/remotes/{remote}/"));
        Ok(name.filter(|_| said.ok).map(str::to_owned))
    }

    /// The whole name of a branch as the remote has it, or as it is here when the remote has none.
    pub async fn as_shared(
        &self,
        root: &Path,
        remote: Option<&str>,
        name: &str,
    ) -> Result<Option<String>, GitError> {
        let there = remote.map(|r| format!("refs/remotes/{r}/{name}"));
        for full in there.into_iter().chain([format!("refs/heads/{name}")]) {
            if commit_at(root, &full).await?.is_some() {
                return Ok(Some(full));
            }
        }
        Ok(None)
    }

    /// How many commits `new` has that none of `old` has. All are whole names, or `--remotes=<name>`.
    pub async fn count(&self, root: &Path, new: &str, old: &[&str]) -> Result<u32, GitError> {
        let args = [&["rev-list", "--count", new, "--not"][..], old].concat();
        let said = look(root, &args).await?;
        match said.line().parse() {
            Ok(count) if said.ok => Ok(count),
            _ => Err(failed(&args, &said)),
        }
    }

    /// What the commits of the checked out branch changed since it left `there`, as a patch.
    pub async fn change_since(&self, root: &Path, there: &str) -> Result<String, GitError> {
        let from = look(root, &["merge-base", there, "HEAD"]).await?;
        if !from.ok {
            // They have no commit in common.
            return Ok(String::new());
        }
        let from = from.line();
        let args = [&["diff-tree", "-r"][..], &PATCH, &[from.as_str(), "HEAD"]].concat();
        patch(root, &args, &[]).await
    }

    /// Whole messages of the last commits that `from` reaches. `args` choose which.
    pub async fn messages(&self, root: &Path, args: &[&str]) -> Result<Vec<String>, GitError> {
        let args = [&["log", "-z", "--format=%B"][..], args, &["--"]].concat();
        let said = look(root, &args).await?;
        match said.ok {
            true => Ok(said.parts()),
            false => Err(failed(&args, &said)),
        }
    }

    /// Makes the branch of this computer that the remote has and this computer has not. Does nothing when it is there.
    pub async fn have_branch(
        &self,
        root: &Path,
        remote: &str,
        branch: &PlanBranch,
    ) -> Result<(), GitError> {
        let name = format!("refs/heads/{}", branch.name());
        if commit_at(root, &name).await?.is_some() {
            return Ok(());
        }
        let there = format!("refs/remotes/{remote}/{}", branch.name());
        if let Some(tip) = commit_at(root, &there).await? {
            git(root, &["update-ref", &name, &tip, ""]).await?;
        }
        Ok(())
    }
}
