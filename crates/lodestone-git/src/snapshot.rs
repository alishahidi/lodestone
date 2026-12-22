//! Looks at a worktree, and keeps what is in it, while somebody works there.

use std::ffi::OsStr;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::command::{git, git_with, try_git, GitError};
use crate::repo::add;
use crate::{Snapshot, Worktree};

/// Where the names of a worktree's snapshots are. Each worktree has its own, and they go with it.
const SNAPSHOTS: &str = "refs/worktree/lodestone-checkpoint";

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
    let state = state_of(tree).await?;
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
    let name = format!("{SNAPSHOTS}/{commit}");
    // Without its log, `git gc` in the person's folder throws the snapshot away: it does not look at
    // the names that other worktrees have for themselves.
    let args = ["update-ref", "--create-reflog", &name, &commit];
    git(&tree.path, &args).await?;
    let since = before.map_or(tree.base.as_str(), |(commit, _)| commit);
    let args = [
        "diff-tree",
        "-r",
        "-z",
        "--name-only",
        "--no-renames",
        "--ignore-submodules=none",
        since,
        &commit,
    ];
    let files = git(&tree.path, &args).await?.parts();
    Ok(Snapshot { commit, files })
}

/// The files as they are now, as one of git's trees.
async fn state_of(tree: &Worktree) -> Result<String, GitError> {
    let mut tries = 1;
    loop {
        match read_files(tree).await {
            // Somebody works there: a file can go away between the moments git lists and reads it.
            Err(GitError::Failed { .. }) if tries < TRIES => tries += 1,
            done => return done,
        }
        tokio::time::sleep(PAUSE).await;
    }
}

async fn read_files(tree: &Worktree) -> Result<String, GitError> {
    let look = Look::at(tree).await?;
    add(&tree.path, &look.env()).await?;
    let state = git_with(&tree.path, &["write-tree"], &look.env()).await?;
    Ok(state.line())
}

/// The files of a snapshot as a tree, and its base. `None` when git does not have it any more.
async fn made_of(tree: &Worktree, commit: &str) -> Result<Option<(String, String)>, GitError> {
    let (files, base) = (format!("{commit}^{{tree}}"), format!("{commit}^1"));
    let made = try_git(&tree.path, &["rev-parse", &files, &base], "").await?;
    let text = made.text();
    let lines = text.split_once('\n').filter(|_| made.ok);
    Ok(lines.map(|(files, base)| (files.to_owned(), base.trim_end().to_owned())))
}
