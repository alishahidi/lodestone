//! Finished work of a task in the user's own folder, as changes that are not committed.
//!
//! Nothing of the user is ever lost here. Everything is made ready beside the folder. A file is written only while it still is
//! what was read a moment ago, and otherwise nothing is written at all. What the user staged stays as it is.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use crate::command::{failed, git, git_told, git_with, path_of, try_git, GitError};
use crate::repo::{
    add, clean, commit_at, head, rebase, require_identity, require_own_repository, REPOSITORY_MODE,
};
use crate::snapshot::Look;
use crate::{Git, Merged, Worktree};

/// The last state of the folder that was kept as a commit, so that the same state is not kept twice.
const LAST: &str = "refs/lodestone/folder";

/// How often the folder is read again when a file in it changes in the moment of writing.
const TRIES: u32 = 5;

/// Gives each landing a folder of its own for what is made ready.
static LANDINGS: AtomicU64 = AtomicU64::new(0);

/// The commit of a task that is being written into the folder. When it is still there at a start, Lodestone was killed.
fn on_the_way(task: &str) -> String {
    format!("refs/lodestone/landing/{task}")
}

/// The commit of a task whose work is in the folder.
fn landed(task: &str) -> String {
    format!("refs/lodestone/landed/{task}")
}

/// What git has at a path: its mode and the name of the content.
type Entry = Option<(String, String)>;

/// One file on its way from one state to another.
struct Step {
    path: PathBuf,
    old: Entry,
    new: Entry,
}

/// What tells that nobody wrote a file since it was read.
type Mark = Option<(SystemTime, u64, u64)>;

fn mark(path: &Path) -> Mark {
    use std::os::unix::fs::MetadataExt;
    let about = path.symlink_metadata().ok()?;
    Some((about.modified().ok()?, about.len(), about.ino()))
}

/// How much of a commit is in the folder without being committed there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InFolder {
    /// None of its files.
    No,
    /// Some of its files are changed, but no one is as the commit has it.
    Changed,
    /// At least one file is just as the commit has it.
    AsItWas,
}

/// Why nothing was written.
enum Stopped {
    /// These files are not what they were when the folder was read.
    Changed(Vec<PathBuf>),
    Git(GitError),
}

impl<E: Into<GitError>> From<E> for Stopped {
    fn from(e: E) -> Self {
        Self::Git(e.into())
    }
}

impl Git {
    /// The state of the user's folder as a commit that is on no branch, or its last commit when nothing else is there. Tracked
    /// and new files, but no ignored ones. Fails when the folder is not on `branch`, or is in the middle of something.
    pub(crate) async fn state(&self, root: &Path, branch: &str) -> Result<String, GitError> {
        self.require_branch(root, branch).await?;
        let base = commit_at(root, "HEAD").await?.ok_or(GitError::NoCommit)?;
        let tree = Worktree {
            path: root.to_owned(),
            base,
        };
        let look = Look::at(&tree).await?;
        add(root, &look.env()).await?;
        let files = look.tree(&tree).await?;
        if files == tree_of(root, &tree.base).await? {
            return Ok(tree.base);
        }
        if let Some(last) = commit_at(root, LAST).await? {
            let is_same = tree_of(root, &last).await? == files;
            if is_same && self.is_in(root, &tree.base, &last).await? {
                return Ok(last);
            }
        }
        let message = "Your folder, as it was when a task began or ended";
        let args = ["commit-tree", &files, "-p", &tree.base, "-m", message];
        let commit = git(root, &args).await?.line();
        git(root, &["update-ref", LAST, &commit]).await?;
        Ok(commit)
    }

    /// Refuses when the folder is not on `branch`, or is in the middle of something.
    async fn require_branch(&self, root: &Path, branch: &str) -> Result<(), GitError> {
        let folder = self.folder(root).await?;
        if let Some(what) = folder.middle {
            return Err(GitError::FolderWaits(format!(
                "Your folder is in the middle of {what}. End it there first."
            )));
        }
        if folder.branch.as_deref() != Some(branch) {
            let now = folder
                .branch
                .map_or_else(|| "no branch is".to_owned(), |b| format!("{b} is"));
            return Err(GitError::FolderWaits(format!(
                "This work is for the branch {branch}, but {now} checked out in your folder. Switch back to {branch} first."
            )));
        }
        Ok(())
    }

    pub(crate) async fn begin(&self, root: &Path, branch: &str) -> Result<String, GitError> {
        // Found out now, and not after a task has spent its tokens. A name helps nobody without a repository.
        require_own_repository(root).await?;
        require_identity(root).await?;
        self.state(root, branch).await
    }

    pub(crate) async fn put_in_folder(
        &self,
        root: &Path,
        tree: &Worktree,
        branch: &str,
        task: &str,
    ) -> Result<Merged, GitError> {
        clean(&tree.path).await?;
        let commit = head(&tree.path).await?;
        let mut last = Vec::new();
        for _ in 0..TRIES {
            let now = self.state(root, branch).await?;
            if tree_of(root, &now).await? != tree_of(root, &tree.base).await? {
                return rebase(tree, now).await;
            }
            // Noted first. So a killed Lodestone can finish what it began.
            git(root, &["update-ref", &on_the_way(task), &commit]).await?;
            let done = write(root, &tree.base, &commit).await;
            if done.is_ok() {
                note_landed(root, task, &commit).await?;
                return Ok(Merged::Done(commit));
            }
            git(root, &["update-ref", "-d", &on_the_way(task)]).await?;
            match done {
                // Somebody saved a file in this moment. It is read again.
                Err(Stopped::Changed(files)) => last = files,
                Err(Stopped::Git(e)) => return Err(e),
                Ok(()) => {}
            }
        }
        Err(in_the_way(&last))
    }

    pub(crate) async fn is_in_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<bool, GitError> {
        if commit_at(root, &landed(task)).await?.as_deref() == Some(commit) {
            return Ok(true);
        }
        if commit_at(root, &on_the_way(task)).await?.as_deref() != Some(commit) {
            return Ok(false);
        }
        self.require_branch(root, branch).await?;
        match write(root, &format!("{commit}^"), commit).await {
            Ok(()) => {
                note_landed(root, task, commit).await?;
                Ok(true)
            }
            Err(Stopped::Git(e)) => Err(e),
            Err(Stopped::Changed(files)) => Err(GitError::Refused(format!(
                "Some of its files are in your folder already, but these were changed since: {}. Nothing more was written.",
                named(&files)
            ))),
        }
    }

    pub(crate) async fn take_out(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        let before = format!("{commit}^");
        self.join(root, branch, commit, &before).await?;
        let kept = format!("refs/lodestone/left/{task}/{commit}");
        git(root, &["update-ref", &kept, commit]).await?;
        git(root, &["update-ref", "-d", &landed(task)]).await?;
        Ok(())
    }

    pub(crate) async fn put_back(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        let kept = format!("refs/lodestone/left/{task}/{commit}");
        if commit_at(root, &kept).await?.is_none() {
            return Err(GitError::Refused(
                "This work was not taken out of your folder, so it cannot come back.".into(),
            ));
        }
        let before = format!("{commit}^");
        self.join(root, branch, &before, commit).await?;
        note_landed(root, task, commit).await
    }

    /// Which of these commits have their change in the folder, not committed.
    pub async fn not_committed(
        &self,
        root: &Path,
        branch: &str,
        commits: &[String],
    ) -> Result<Vec<InFolder>, GitError> {
        let now = self.state(root, branch).await?;
        let mine = steps(root, "HEAD", &now).await?;
        let mine: HashMap<PathBuf, Entry> = mine.into_iter().map(|s| (s.path, s.new)).collect();
        let mut found = Vec::new();
        for commit in commits {
            // A commit that is gone says nothing.
            let its = steps(root, &format!("{commit}^"), commit).await;
            let its = its.unwrap_or_default();
            let there = its.iter().filter_map(|s| Some((s, mine.get(&s.path)?)));
            found.push(
                there.fold(InFolder::No, |all, (step, now)| match step.new == *now {
                    true => InFolder::AsItWas,
                    false => all.max(InFolder::Changed),
                }),
            );
        }
        Ok(found)
    }

    /// Joins the change between two commits with what is in the folder now, and writes the result there. Nothing is written
    /// when the two do not fit.
    async fn join(&self, root: &Path, branch: &str, from: &str, to: &str) -> Result<(), GitError> {
        let mut last = Vec::new();
        for _ in 0..TRIES {
            let now = self.state(root, branch).await?;
            let base = format!("--merge-base={from}");
            let args = [
                "merge-tree",
                "--write-tree",
                "--name-only",
                "--no-messages",
                "-z",
                &base,
                &now,
                to,
            ];
            let output = try_git(root, &args, "").await?;
            let mut parts = output.parts().into_iter();
            let joined = parts.next().unwrap_or_default();
            if !output.ok {
                let files: Vec<String> = parts.collect();
                if files.is_empty() {
                    return Err(failed(&args, &output));
                }
                return Err(GitError::Refused(format!(
                    "The same lines of {} were changed since. Nothing was written.",
                    files.join(", ")
                )));
            }
            match write(root, &now, &joined).await {
                Ok(()) => return Ok(()),
                Err(Stopped::Git(e)) => return Err(e),
                Err(Stopped::Changed(files)) => last = files,
            }
        }
        Err(in_the_way(&last))
    }
}

fn in_the_way(files: &[PathBuf]) -> GitError {
    GitError::FolderWaits(format!(
        "These files in your folder are in the way: git ignores them or was told not to look at them, or they change all the time: {}. Nothing was written there.",
        named(files)
    ))
}

fn named(files: &[PathBuf]) -> String {
    let all: Vec<_> = files.iter().map(|f| f.to_string_lossy()).collect();
    all.join(", ")
}

async fn tree_of(root: &Path, commit: &str) -> Result<String, GitError> {
    let name = format!("{commit}^{{tree}}");
    Ok(git(root, &["rev-parse", "--verify", &name]).await?.line())
}

async fn note_landed(root: &Path, task: &str, commit: &str) -> Result<(), GitError> {
    git(root, &["update-ref", &landed(task), commit]).await?;
    git(root, &["update-ref", "-d", &on_the_way(task)]).await?;
    // The next task often begins with just these files. Whether it does is looked at then.
    git(root, &["update-ref", LAST, commit]).await?;
    Ok(())
}

/// The files that differ between two states.
async fn steps(root: &Path, from: &str, to: &str) -> Result<Vec<Step>, GitError> {
    let args = ["diff-tree", "-r", "--raw", "-z", "--no-renames", from, to];
    let output = git(root, &args).await?;
    let parts: Vec<&[u8]> = output.raw_parts().collect();
    let mut steps = Vec::new();
    for pair in parts.as_chunks::<2>().0 {
        // `:old-mode new-mode old-id new-id status`
        let about = String::from_utf8_lossy(pair[0]).into_owned();
        let fields: Vec<&str> = about.trim_start_matches(':').split(' ').collect();
        let [old_mode, new_mode, old_id, new_id, _] = fields[..] else {
            return Err(GitError::Refused(format!(
                "Git said something unknown: {about}"
            )));
        };
        let entry = |mode: &str, id: &str| {
            let is_there = mode != "000000";
            is_there.then(|| (mode.to_owned(), id.to_owned()))
        };
        let step = Step {
            path: path_of(pair[1]),
            old: entry(old_mode, old_id),
            new: entry(new_mode, new_id),
        };
        if [old_mode, new_mode].contains(&REPOSITORY_MODE) {
            return Err(GitError::Refused(format!(
                "{} is a repository of its own. Lodestone does not write it into your folder.",
                step.path.display()
            )));
        }
        steps.push(step);
    }
    Ok(steps)
}

/// What is made ready beside the folder. It goes away with this value.
struct Ready {
    home: PathBuf,
}

impl Ready {
    /// Takes the new files out of git, with their modes and as the user's settings want their line ends.
    async fn make(root: &Path, to: &str, steps: &[Step]) -> Result<Self, GitError> {
        let place = git(root, &["rev-parse", "--absolute-git-dir"]).await?;
        let number = LANDINGS.fetch_add(1, Ordering::Relaxed);
        let own = format!("lodestone-landing-{}-{number}", std::process::id());
        let ready = Self {
            home: PathBuf::from(place.line()).join(own),
        };
        std::fs::create_dir_all(ready.old(Path::new("")))?;
        std::fs::create_dir_all(ready.fresh(Path::new("")))?;
        let index = ready.home.join("index");
        let env = [("GIT_INDEX_FILE", index.as_os_str())];
        git_with(root, &["read-tree", to], &env).await?;
        let mut paths = Vec::new();
        for step in steps.iter().filter(|s| s.new.is_some()) {
            paths.extend_from_slice(step.path.as_os_str().as_bytes());
            paths.push(0);
        }
        let prefix = format!("--prefix={}/", ready.fresh(Path::new("")).display());
        let args = ["checkout-index", "--force", &prefix, "-z", "--stdin"];
        git_told(root, &args, &paths, &env).await?;
        Ok(ready)
    }

    fn fresh(&self, path: &Path) -> PathBuf {
        self.home.join("new").join(path)
    }

    fn old(&self, path: &Path) -> PathBuf {
        self.home.join("old").join(path)
    }
}

impl Drop for Ready {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.home) {
            tracing::warn!(error = %e, "what was made ready for a folder was not removed");
        }
    }
}

/// Brings the files of the folder from one state to another. All of them or none. A file that has its new state already is
/// left alone, so this can be done again after it was interrupted.
async fn write(root: &Path, from: &str, to: &str) -> Result<(), Stopped> {
    let steps = steps(root, from, to).await?;
    let ready = Ready::make(root, to, &steps).await?;
    let marks: Vec<Mark> = steps.iter().map(|s| mark(&root.join(&s.path))).collect();
    let there = entries(root).await?;
    let unseen = unseen(root).await?;
    let mut open = Vec::new();
    let mut changed = Vec::new();
    for (step, mark) in steps.into_iter().zip(marks) {
        let now = there.get(&step.path).cloned();
        // A file that git does not list, because it is ignored, belongs to the user too.
        let is_hidden = now.is_none() && mark.is_some() && !root.join(&step.path).is_dir();
        if !is_hidden && now == step.new {
            continue;
        }
        // Git does not look at such a file, so an edit in it is not in `now`.
        let is_unseen = mark.is_some() && unseen.contains(&step.path);
        if is_hidden || is_unseen || now != step.old {
            changed.push(step.path);
        } else {
            open.push((step, mark));
        }
    }
    if !changed.is_empty() {
        return Err(Stopped::Changed(changed));
    }
    // What goes away goes first: a folder can take the place of a file.
    open.sort_by_key(|(step, _)| step.new.is_some());
    let mut done: Vec<(&Step, Mark)> = Vec::new();
    for (step, before) in &open {
        match put(root, &ready, step, *before) {
            Ok(after) => done.push((step, after)),
            Err(e) => {
                for (step, after) in done.iter().rev() {
                    undo(root, &ready, step, *after);
                }
                return Err(e);
            }
        }
    }
    Ok(())
}

/// The files that the user told git not to look at (`skip-worktree`, `assume-unchanged`), as people do for their own settings.
async fn unseen(root: &Path) -> Result<HashSet<PathBuf>, GitError> {
    let listed = git(root, &["ls-files", "-v", "-z"]).await?;
    // A letter, a space, and the path. `S` is skipped, and a small letter is taken for unchanged.
    let read = |line: &[u8]| {
        let is_unseen = line
            .first()
            .is_some_and(|l| *l == b'S' || l.is_ascii_lowercase());
        is_unseen.then(|| line.get(2..).map(path_of)).flatten()
    };
    Ok(listed.raw_parts().filter_map(read).collect())
}

/// Every file of the folder as git sees it now.
async fn entries(root: &Path) -> Result<HashMap<PathBuf, (String, String)>, GitError> {
    let tree = Worktree {
        path: root.to_owned(),
        base: String::new(),
    };
    let look = Look::at(&tree).await?;
    add(root, &look.env()).await?;
    let listed = git_with(root, &["ls-files", "--stage", "-z"], &look.env()).await?;
    let read = |line: &[u8]| {
        let at = line.iter().position(|b| *b == b'\t')?;
        let about = String::from_utf8_lossy(&line[..at]).into_owned();
        let mut fields = about.split(' ').map(str::to_owned);
        Some((path_of(&line[at + 1..]), (fields.next()?, fields.next()?)))
    };
    Ok(listed.raw_parts().filter_map(read).collect())
}

/// Puts one file in its place, and gives how it is then. The old one is kept beside the folder until all are done.
fn put(root: &Path, ready: &Ready, step: &Step, before: Mark) -> Result<Mark, Stopped> {
    let place = root.join(&step.path);
    let is_folder = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_dir());
    if step.old.is_some() {
        let old = ready.old(&step.path);
        std::fs::create_dir_all(old.parent().unwrap_or(&old))?;
        // The same file under a second name, or a copy where that is not possible.
        if std::fs::hard_link(&place, &old).is_err() {
            std::fs::copy(&place, &old)?;
        }
    }
    let is_same = || match step.old {
        Some(_) => mark(&place) == before,
        None => mark(&place).is_none() || is_folder(&place),
    };
    if !is_same() {
        return Err(Stopped::Changed(vec![step.path.clone()]));
    }
    if step.new.is_none() {
        std::fs::remove_file(&place)?;
        remove_empty(root, &step.path);
        return Ok(None);
    }
    make_folders(root, &step.path)?;
    if is_folder(&place) {
        // Only an empty one goes away.
        if std::fs::remove_dir(&place).is_err() {
            return Err(Stopped::Changed(vec![step.path.clone()]));
        }
    }
    move_to(&ready.fresh(&step.path), &place)?;
    Ok(mark(&place))
}

/// Puts one file back as it was, unless somebody wrote it since.
fn undo(root: &Path, ready: &Ready, step: &Step, after: Mark) {
    let place = root.join(&step.path);
    if mark(&place) != after {
        tracing::warn!(file = %step.path.display(), "a file was changed while it was put back, so it stays");
        return;
    }
    let back = match step.old {
        Some(_) => {
            make_folders(root, &step.path).and_then(|()| move_to(&ready.old(&step.path), &place))
        }
        None => std::fs::remove_file(&place).map(|()| remove_empty(root, &step.path)),
    };
    if let Err(e) = back {
        tracing::error!(file = %step.path.display(), error = %e, "a file was not put back");
    }
}

/// Moves a file over another one in one step, so nobody ever sees half of it.
fn move_to(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            let name = to.file_name().unwrap_or_default().to_string_lossy();
            let beside = to.with_file_name(format!(".{name}.lodestone-{}", std::process::id()));
            if from.is_symlink() {
                std::os::unix::fs::symlink(std::fs::read_link(from)?, &beside)?;
            } else {
                std::fs::copy(from, &beside)?;
            }
            std::fs::rename(&beside, to)
        }
        done => done,
    }
}

/// Makes the folders above a file. Never goes through a link: it can lead out of the project.
fn make_folders(root: &Path, path: &Path) -> std::io::Result<()> {
    let mut at = root.to_owned();
    for part in path.parent().into_iter().flat_map(Path::components) {
        let Component::Normal(part) = part else {
            return Err(std::io::Error::other("a path leads out of the project"));
        };
        at.push::<&OsStr>(part);
        match at.symlink_metadata() {
            Ok(about) if about.is_dir() => {}
            Ok(_) => {
                let why = format!("{} is in the way: it is no folder", at.display());
                return Err(std::io::Error::other(why));
            }
            Err(_) => std::fs::create_dir(&at)?,
        }
    }
    Ok(())
}

/// Removes the folders above a file that are empty now, as git does.
fn remove_empty(root: &Path, path: &Path) {
    for above in path.ancestors().skip(1) {
        if above.as_os_str().is_empty() || std::fs::remove_dir(root.join(above)).is_err() {
            return;
        }
    }
}
