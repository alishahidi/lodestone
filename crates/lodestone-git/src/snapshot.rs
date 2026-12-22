//! Looks at a worktree, and keeps what is in it, while somebody works there.

use std::ffi::OsStr;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::command::{git, git_told, git_with, try_git, GitError};
use crate::repo::{add, changes, unlock, BASE, CLEAN, COLLECTED};
use crate::{Change, ChangeKind, Snapshot, Worktree};

/// Where the names of a worktree's snapshots are. Each worktree has its own, and they go with it.
const SNAPSHOTS: &str = "refs/worktree/lodestone-checkpoint";

/// The names of what was taken away on the way back from a snapshot because only that one ignored it.
const TAKEN_AWAY: &str = "refs/worktree/lodestone-taken-away";

/// How often the files are read when one of them goes away meanwhile.
const TRIES: u32 = 6;
/// The pause before they are read again.
const PAUSE: Duration = Duration::from_millis(50);

/// Gives each look at a worktree its own index file.
static LOOKS: AtomicU64 = AtomicU64::new(0);

/// A copy of a worktree's index, so that git can take in the files without a change to the index of
/// those who work there. It goes away with this value, also when nobody waits for git any more.
pub(crate) struct Look {
    index: PathBuf,
}

impl Look {
    pub(crate) async fn at(tree: &Worktree) -> Result<Self, GitError> {
        let place = git(&tree.path, &["rev-parse", "--git-path", "index"]).await?;
        let index = tree.path.join(place.line());
        let number = LOOKS.fetch_add(1, Ordering::Relaxed);
        let copy = index.with_file_name(format!("index.look-{}-{number}", std::process::id()));
        // A copy knows which files did not change, so git reads only the others.
        let mut from = File::open(&index)?;
        let written = from.metadata()?.modified()?;
        let look = Self { index: copy };
        let mut to = File::create(&look.index)?;
        std::io::copy(&mut from, &mut to)?;
        // Git reads a file again that is as new as its index: it may have changed in the same
        // second. A copy with a newer time would hide such a change.
        to.set_modified(written)?;
        Ok(look)
    }

    /// What git needs in its environment to use the copy.
    pub(crate) fn env(&self) -> [(&str, &OsStr); 1] {
        [("GIT_INDEX_FILE", self.index.as_os_str())]
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        // A git that was killed leaves its lock.
        let mut lock = self.index.clone().into_os_string();
        lock.push(".lock");
        for file in [lock.into(), self.index.clone()] {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    tracing::warn!(error = %e, "a copy of an index was not removed");
                }
                _ => {}
            }
        }
    }
}

/// See [`crate::Vcs::snapshot`].
pub(crate) async fn snapshot(tree: &Worktree, before: Option<&str>) -> Result<Snapshot, GitError> {
    let state = state_of(tree, before).await?;
    let before = match before {
        Some(commit) => made_of(tree, commit).await?.map(|made| (commit, made)),
        None => None,
    };
    if let Some((commit, made)) = &before {
        if *made == (state.clone(), tree.base.clone()) {
            return Ok(Snapshot {
                commit: (*commit).to_owned(),
                files: Vec::new(),
            });
        }
    }
    let message = "The files of a task after a step";
    let args = ["commit-tree", &state, "-p", &tree.base, "-m", message];
    let commit = git(&tree.path, &args).await?.line();
    name(tree, SNAPSHOTS, &commit, &commit).await?;
    let since = before.map_or(tree.base.as_str(), |(commit, _)| commit);
    let files = compare(tree, since, &commit).await?;
    let files = files.into_iter().map(|c| c.path).collect();
    Ok(Snapshot { commit, files })
}

/// Gives a commit a name that only this worktree knows, so that it is kept.
async fn name(tree: &Worktree, group: &str, of: &str, commit: &str) -> Result<(), GitError> {
    let name = format!("{group}/{of}");
    // Without its log, `git gc` in the person's folder throws the commit away: it does not look at
    // the names that other worktrees have for themselves.
    let args = ["update-ref", "--create-reflog", &name, commit];
    git(&tree.path, &args).await.map(drop)
}

/// See [`crate::Vcs::compare`].
pub(crate) async fn compare(
    tree: &Worktree,
    from: &str,
    to: &str,
) -> Result<Vec<Change>, GitError> {
    let args = [
        "diff-tree",
        "-r",
        "-z",
        "--raw",
        "--no-renames",
        "--ignore-submodules=none",
        from,
        to,
    ];
    Ok(changes(&git(&tree.path, &args).await?))
}

/// See [`crate::Vcs::go_to`].
pub(crate) async fn go_to(
    tree: &Worktree,
    from: &str,
    snapshot: &str,
) -> Result<Worktree, GitError> {
    let path = &tree.path;
    let Some((files, base)) = made_of(tree, snapshot).await? else {
        return Err(GitError::Failed {
            command: "read-tree".into(),
            reason: "these files are not kept any more.".into(),
        });
    };
    // A session that was ended in the middle of a git command leaves its lock.
    unlock(path).await?;
    // Git takes away and replaces only what it knows. So first everything there is.
    add(path, &[]).await?;
    git(path, &["read-tree", "--reset", "-u", &files]).await?;
    // What was ignored until now would be new work here, and get into the task's commit.
    keep_the_rest(tree, from, snapshot).await?;
    git(path, &CLEAN).await?;
    bring_the_rest(tree, snapshot).await?;
    // The worktree stands on its base again. Not `reset`: that would move a branch that the session
    // checked out here.
    git(path, &["update-ref", "--no-deref", "HEAD", &base]).await?;
    git(path, &["update-ref", COLLECTED, &files]).await?;
    git(path, &["update-ref", BASE, &base]).await?;
    // Its work is a change that nobody collected, as while a session works.
    git(path, &["read-tree", "--reset", &base]).await?;
    Ok(Worktree {
        path: path.clone(),
        base,
    })
}

/// Keeps the files that are about to be taken away and are in no snapshot, for the way back to `from`.
/// The index knows the files of the snapshot `to`.
async fn keep_the_rest(tree: &Worktree, from: &str, to: &str) -> Result<(), GitError> {
    let look = Look::at(tree).await?;
    let there = git_with(&tree.path, &["write-tree"], &look.env()).await?;
    add(&tree.path, &look.env()).await?;
    let all = git_with(&tree.path, &["write-tree"], &look.env()).await?;
    if all.line() == there.line() {
        return Ok(());
    }
    let message = "Files that were ignored";
    let args = ["commit-tree", &all.line(), "-p", to, "-m", message];
    let commit = git(&tree.path, &args).await?.line();
    name(tree, TAKEN_AWAY, from, &commit).await
}

/// Brings back what was taken away on the way from this snapshot.
async fn bring_the_rest(tree: &Worktree, snapshot: &str) -> Result<(), GitError> {
    let rest = format!("{TAKEN_AWAY}/{snapshot}");
    let known = ["rev-parse", "--verify", "--quiet", &rest];
    if !try_git(&tree.path, &known, "").await?.ok {
        return Ok(());
    }
    let missing: String = compare(tree, &format!("{rest}^"), &rest)
        .await?
        .iter()
        .filter(|c| tree.path.join(&c.path).symlink_metadata().is_err())
        .map(|c| format!("{}\0", c.path))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let source = format!("--source={rest}");
    let args = [
        "restore",
        &source,
        "--worktree",
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ];
    let env = [("GIT_LITERAL_PATHSPECS", OsStr::new("1"))];
    git_told(&tree.path, &args, &missing, &env).await.map(drop)
}

/// The files as they are now, as one of git's trees.
async fn state_of(tree: &Worktree, before: Option<&str>) -> Result<String, GitError> {
    let mut tries = 1;
    loop {
        match read_files(tree, before).await {
            // Somebody works there: a file can go away between the moments git lists and reads it.
            Err(GitError::Failed { .. }) if tries < TRIES => tries += 1,
            done => return done,
        }
        tokio::time::sleep(PAUSE).await;
    }
}

async fn read_files(tree: &Worktree, before: Option<&str>) -> Result<String, GitError> {
    let look = Look::at(tree).await?;
    add(&tree.path, &look.env()).await?;
    let state = git_with(&tree.path, &["write-tree"], &look.env()).await?;
    let state = state.line();
    let Some(before) = before else {
        return Ok(state);
    };
    if !keep_ignored(tree, &look, before, &state).await? {
        return Ok(state);
    }
    let state = git_with(&tree.path, &["write-tree"], &look.env()).await?;
    Ok(state.line())
}

/// Takes in the files that were in the snapshot `before` and are only ignored since then. True when
/// there are some.
async fn keep_ignored(
    tree: &Worktree,
    look: &Look,
    before: &str,
    state: &str,
) -> Result<bool, GitError> {
    if made_of(tree, before).await?.is_none() {
        return Ok(false);
    }
    let is_there = |c: &Change| {
        let file = tree.path.join(&c.path).symlink_metadata();
        c.kind == ChangeKind::Deleted && file.is_ok_and(|f| !f.is_dir())
    };
    let changes = compare(tree, before, state).await?;
    let left: String = changes
        .iter()
        .filter(|c| is_there(c))
        .map(|c| format!("{}\0", c.path))
        .collect();
    if left.is_empty() {
        return Ok(false);
    }
    let args = [
        "add",
        "--force",
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ];
    let env = [
        &look.env()[..],
        &[("GIT_LITERAL_PATHSPECS", OsStr::new("1"))],
    ]
    .concat();
    match git_told(&tree.path, &args, &left, &env).await {
        Ok(_) => Ok(true),
        // For example files of a folder that is a repository of its own now.
        Err(GitError::Failed { reason, .. }) => {
            tracing::warn!(reason, "ignored files are not in a snapshot any more");
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// The files of a snapshot as a tree, and its base. `None` when git does not have it any more.
async fn made_of(tree: &Worktree, commit: &str) -> Result<Option<(String, String)>, GitError> {
    let (files, base) = (format!("{commit}^{{tree}}"), format!("{commit}^1"));
    let made = try_git(&tree.path, &["rev-parse", &files, &base], "").await?;
    let text = made.text();
    let lines = text.split_once('\n').filter(|_| made.ok);
    Ok(lines.map(|(files, base)| (files.to_owned(), base.trim_end().to_owned())))
}
