//! Looks at a worktree, and keeps what is in it, while somebody works there.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::command::{git, git_told, git_with, path_of, try_git, GitError, Output};
use crate::repo::{add, changes, unlock, BASE, CLEAN, COLLECTED, REPOSITORY_MODE};
use crate::{Change, Snapshot, Worktree};

/// Where the names of a worktree's snapshots are. Each worktree has its own, and they go with it.
const SNAPSHOTS: &str = "refs/worktree/lodestone-checkpoint";

/// The names of what was taken away on the way back from a snapshot because only that one ignored it.
const TAKEN_AWAY: &str = "refs/worktree/lodestone-taken-away";

/// The snapshot that a worktree is on its way from. It is there until all files are in their place.
const ON_THE_WAY: &str = "refs/worktree/lodestone-on-the-way";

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
        let (index, look) = Self::empty(tree).await?;
        // A copy knows which files did not change, so git reads only the others.
        let mut from = File::open(&index)?;
        let written = from.metadata()?.modified()?;
        let mut to = File::create(&look.index)?;
        std::io::copy(&mut from, &mut to)?;
        // Git reads a file again that is as new as its index: it may have changed in the same
        // second. A copy with a newer time would hide such a change.
        to.set_modified(written)?;
        Ok(look)
    }

    /// An index without a file in it, and the place of the worktree's own.
    async fn empty(tree: &Worktree) -> Result<(PathBuf, Self), GitError> {
        let place = git(&tree.path, &["rev-parse", "--git-path", "index"]).await?;
        let own = tree.path.join(place.line());
        let number = LOOKS.fetch_add(1, Ordering::Relaxed);
        let index = own.with_file_name(format!("index.look-{}-{number}", std::process::id()));
        Ok((own, Self { index }))
    }

    /// All its files, as one of git's trees.
    pub(crate) async fn tree(&self, tree: &Worktree) -> Result<String, GitError> {
        let written = git_with(&tree.path, &["write-tree"], &self.env()).await?;
        Ok(written.line())
    }

    /// Takes in these, also when they are ignored.
    async fn force(&self, tree: &Worktree, paths: &[u8]) -> Result<(), GitError> {
        let args = [
            "add",
            "--force",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ];
        let literal = [("GIT_LITERAL_PATHSPECS", OsStr::new("1"))];
        let env = [&self.env()[..], &literal].concat();
        git_told(&tree.path, &args, paths, &env).await.map(drop)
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
    Ok(changes(&compared(tree, from, to).await?))
}

async fn compared(tree: &Worktree, from: &str, to: &str) -> Result<Output, GitError> {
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
    git(&tree.path, &args).await
}

/// A file as git knows it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Known {
    /// Its name, byte for byte.
    name: Vec<u8>,
    mode: String,
    id: String,
}

/// The files that only `to` has.
async fn only_in(tree: &Worktree, to: &str, from: &str) -> Result<BTreeSet<Known>, GitError> {
    let output = compared(tree, from, to).await?;
    let parts: Vec<&[u8]> = output.raw_parts().collect();
    let new = parts.as_chunks::<2>().0.iter().filter_map(|part| {
        // `:old-mode new-mode old-id new-id status`
        let facts = String::from_utf8_lossy(part[0]);
        let facts: Vec<&str> = facts.split(' ').collect();
        let [_, mode, _, id, "A"] = facts[..] else {
            return None;
        };
        Some(Known {
            name: part[1].to_owned(),
            mode: mode.to_owned(),
            id: id.to_owned(),
        })
    });
    Ok(new.collect())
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
    let mut rest = Rest::of(tree, from).await?;
    let here = git(path, &["write-tree"]).await?.line();
    let in_the_way = in_the_way(tree, &here, &files).await?;
    let begun = rest.left_over(&here, &files).await?;
    rest.keep([in_the_way, begun].concat()).await?;
    git(path, &["read-tree", "--reset", "-u", &files]).await?;
    // What was ignored until now would be new work here, and get into the task's commit.
    let look = Look::at(tree).await?;
    add(path, &look.env()).await?;
    let all = look.tree(tree).await?;
    let not_ignored = only_in(tree, &all, &files).await?;
    rest.keep(not_ignored.into_iter().collect()).await?;
    git(path, &CLEAN).await?;
    bring_the_rest(tree, snapshot).await?;
    // The worktree stands on its base again. Not `reset`: that would move a branch that the session
    // checked out here.
    git(path, &["update-ref", "--no-deref", "HEAD", &base]).await?;
    git(path, &["update-ref", COLLECTED, &files]).await?;
    git(path, &["update-ref", BASE, &base]).await?;
    // Its work is a change that nobody collected, as while a session works.
    git(path, &["read-tree", "--reset", &base]).await?;
    git(path, &["update-ref", "-d", ON_THE_WAY]).await?;
    Ok(Worktree {
        path: path.clone(),
        base,
    })
}

/// The ignored files that are where the files of `to` belong. Git would write over them.
async fn in_the_way(tree: &Worktree, here: &str, to: &str) -> Result<Vec<Known>, GitError> {
    let new = only_in(tree, to, here).await?;
    let found: BTreeSet<&[u8]> = new.iter().filter_map(|k| blocked_at(tree, k)).collect();
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let look = Look::at(tree).await?;
    look.force(tree, &found.into_iter().collect::<Vec<_>>().join(&0))
        .await?;
    let all = look.tree(tree).await?;
    let known = only_in(tree, &all, here).await?;
    if let Some(inner) = known.iter().find(|k| k.mode == REPOSITORY_MODE) {
        // Its history would be lost.
        let name = String::from_utf8_lossy(&inner.name);
        return Err(GitError::Failed {
            command: "read-tree".into(),
            reason: format!("the folder {name} is a repository of its own, and it is in the way."),
        });
    }
    Ok(known.into_iter().collect())
}

/// What is where this file belongs: something with its name, or a file where it needs a folder.
fn blocked_at<'a>(tree: &Worktree, new: &'a Known) -> Option<&'a [u8]> {
    if let Some(file) = file_above(tree, &new.name) {
        return Some(file);
    }
    let there = tree.path.join(path_of(&new.name)).symlink_metadata().ok()?;
    // A repository inside is only a folder for git.
    (new.mode != REPOSITORY_MODE || !there.is_dir()).then_some(&new.name)
}

/// The first part of a name that is no folder but a file or a link.
fn file_above<'a>(tree: &Worktree, name: &'a [u8]) -> Option<&'a [u8]> {
    let ends = name.iter().enumerate().filter(|(_, b)| **b == b'/');
    let mut above = ends.map(|(end, _)| &name[..end]);
    above.find(|folder| {
        let there = tree.path.join(path_of(folder)).symlink_metadata();
        there.is_ok_and(|t| !t.is_dir())
    })
}

/// The files that are taken away on the way from a snapshot and are in none, for the way back to it.
struct Rest<'a> {
    tree: &'a Worktree,
    from: &'a str,
    /// An earlier try did not come to its end. What it kept is what was there.
    again: bool,
}

impl<'a> Rest<'a> {
    async fn of(tree: &'a Worktree, from: &'a str) -> Result<Self, GitError> {
        let known = ["rev-parse", "--verify", "--quiet", ON_THE_WAY];
        let known = try_git(&tree.path, &known, "").await?;
        let again = known.ok && known.line() == from;
        Ok(Self { tree, from, again })
    }

    /// Files that an earlier try left between the two snapshots, and that nobody ignores any more.
    async fn left_over(&self, here: &str, to: &str) -> Result<Vec<Known>, GitError> {
        if !self.again || made_of(self.tree, self.from).await?.is_none() {
            return Ok(Vec::new());
        }
        let not_before = only_in(self.tree, here, self.from).await?;
        let not_after = only_in(self.tree, here, to).await?;
        Ok(not_before.intersection(&not_after).cloned().collect())
    }

    /// Keeps these before git takes them away.
    async fn keep(&mut self, files: Vec<Known>) -> Result<(), GitError> {
        let path = &self.tree.path;
        let kept = format!("{TAKEN_AWAY}/{}", self.from);
        if !self.again {
            // What was there when somebody went away from here the last time does not count any more.
            git(path, &["update-ref", "-d", &kept]).await?;
        }
        if !files.is_empty() {
            self.add_to(&kept, files).await?;
        }
        // From here on files go away.
        git(path, &["update-ref", ON_THE_WAY, self.from]).await?;
        self.again = true;
        Ok(())
    }

    async fn add_to(&self, kept: &str, files: Vec<Known>) -> Result<(), GitError> {
        let path = &self.tree.path;
        let mut lines = Vec::new();
        for file in files {
            lines.extend(format!("{} {}\t", file.mode, file.id).bytes());
            lines.extend(file.name);
            lines.push(0);
        }
        let known = ["rev-parse", "--verify", "--quiet", kept];
        if try_git(path, &known, "").await?.ok {
            // Of two with one name the last one counts.
            let earlier = git(path, &["ls-tree", "-r", "-z", kept]).await?;
            lines.extend(earlier.stdout);
        }
        let (_, look) = Look::empty(self.tree).await?;
        let args = ["update-index", "-z", "--index-info"];
        git_told(path, &args, &lines, &look.env()).await?;
        let all = look.tree(self.tree).await?;
        let args = ["commit-tree", &all, "-m", "Files that were ignored"];
        let commit = git(path, &args).await?.line();
        name(self.tree, TAKEN_AWAY, self.from, &commit).await
    }
}

/// Brings back what was taken away on the way from this snapshot, where nothing else is now.
async fn bring_the_rest(tree: &Worktree, snapshot: &str) -> Result<(), GitError> {
    let rest = format!("{TAKEN_AWAY}/{snapshot}");
    let known = ["rev-parse", "--verify", "--quiet", &rest];
    if !try_git(&tree.path, &known, "").await?.ok {
        return Ok(());
    }
    let names = ["ls-tree", "-r", "-z", "--name-only", &rest];
    let names = git(&tree.path, &names).await?;
    let is_free = |name: &&[u8]| {
        let there = tree.path.join(path_of(name)).symlink_metadata();
        there.is_err() && file_above(tree, name).is_none()
    };
    let missing: Vec<&[u8]> = names.raw_parts().filter(is_free).collect();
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
    let missing = missing.join(&0);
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
    let state = look.tree(tree).await?;
    let Some(before) = before else {
        return Ok(state);
    };
    if !keep_ignored(tree, &look, before, &state).await? {
        return Ok(state);
    }
    look.tree(tree).await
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
    let is_there = |k: &&Known| {
        let file = tree.path.join(path_of(&k.name)).symlink_metadata();
        file.is_ok_and(|f| !f.is_dir())
    };
    let gone = only_in(tree, before, state).await?;
    let left = gone.iter().filter(is_there).map(|k| k.name.as_slice());
    let left = left.collect::<Vec<_>>().join(&0);
    if left.is_empty() {
        return Ok(false);
    }
    match look.force(tree, &left).await {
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
