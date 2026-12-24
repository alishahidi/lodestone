//! What Lodestone does with git: one branch per plan, one worktree per task.
//!
//! Tasks work only in Lodestone's own worktrees. Finished work comes into the person's own folder, not committed: see `land`.
//! Everything else there happens only by their click: see `folder`, and `branches` for other branches and remotes.

mod branches;
mod command;
mod copies;
mod copy;
mod discard;
mod folder;
mod land;
mod repo;
mod snapshot;

pub use branches::{LocalBranch, Standing};
pub use command::GitError;
pub use copies::{copied, put_copies, take_copies, values_in_files, values_of_copies, CopyError};
pub use copy::{check_address, copy};
pub use discard::remove_folder;
pub use folder::{Folder, FolderLook};
pub use repo::Git;

use std::future::Future;
use std::path::{Path, PathBuf};

/// A branch by its name: one that collects the commits of a piece of work, or one that such work starts from. The name can
/// stand in any command. Who writes to it decides whether they may: see `branches` in the app's commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanBranch(String);

impl PlanBranch {
    /// Reads a name such as `feat/many-currencies`. `None` when it cannot be the name of a branch.
    pub fn new(name: &str) -> Option<Self> {
        let is_fine = lodestone_domain::branches::name_problem(name).is_none();
        is_fine.then(|| Self(name.to_owned()))
    }

    /// Its name, e.g. `lodestone/many-currencies`.
    pub fn name(&self) -> &str {
        &self.0
    }

    fn full_name(&self) -> String {
        format!("refs/heads/{}", self.0)
    }
}

/// A folder of its own for one task, with the files of a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    /// The folder.
    pub path: PathBuf,
    /// The commit its changes are compared with.
    pub base: String,
}

/// How a file differs from the base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// New.
    Added,
    /// Changed.
    Modified,
    /// Deleted.
    Deleted,
}

/// A file that differs from the base. A renamed file is one deleted and one added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Its path in the project, with `/`.
    pub path: String,
    /// What happened to it.
    pub kind: ChangeKind,
    /// True for a repository inside the project. Git would keep only its commit id, so the files
    /// in it would be lost.
    pub is_repository: bool,
}

/// An ordinary file in a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedFile {
    /// Its path in the project, with `/`.
    pub path: String,
    /// Git's name for its content: another content has another one.
    pub id: String,
}

/// An address the person's repository pushes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushAddress {
    /// As it is written in the settings of the repository.
    pub url: String,
    /// True when it is only for pushing (`pushurl`).
    pub only_push: bool,
}

/// What came of bringing a commit into the plan's branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    /// The branch ends with this commit now.
    Done(String),
    /// The branch had moved on. The commit is on top of it now, only in the worktree: this
    /// combination was never checked.
    Moved(Worktree),
    /// The branch had moved on, and these files do not fit together. Nothing changed.
    Conflict(Vec<String>),
}

/// The files of a worktree at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The commit that holds them, on no branch. Its only parent is the base they were compared with.
    pub commit: String,
    /// The paths that differ from the snapshot before, with `/`.
    pub files: Vec<String>,
}

/// The version control a task needs.
pub trait Vcs: Send + Sync {
    /// Makes sure that the plan's branch exists, made from the commit the person has checked out,
    /// and gives its last commit. Refuses a project that cannot be worked on, with the reason.
    fn open_branch(
        &self,
        root: &Path,
        branch: &PlanBranch,
    ) -> impl Future<Output = Result<String, GitError>> + Send;

    /// Moves a branch without commits of its own up to `base`, or to what the person has checked out, so that a task sees
    /// what was merged meanwhile. Gives its last commit. One with commits that are not there stays where it is.
    fn catch_up(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: Option<&PlanBranch>,
    ) -> impl Future<Output = Result<String, GitError>> + Send;

    /// Makes a worktree at `path` with the files of `commit`. What a stopped task left there is
    /// kept as a commit under `refs/lodestone/left/` first.
    fn add_worktree(
        &self,
        root: &Path,
        path: &Path,
        commit: &str,
    ) -> impl Future<Output = Result<Worktree, GitError>> + Send;

    /// Collects every change in the worktree for the next commit, and lists it. Ignored files are
    /// left out. A later change is not in the commit unless this is called again, also when somebody
    /// adds it to the index.
    fn collect(
        &self,
        tree: &Worktree,
    ) -> impl Future<Output = Result<Vec<Change>, GitError>> + Send;

    /// Brings the files back to what was collected last, or to the base before that. Takes away what
    /// the project's checks left behind, but not the packages they installed.
    fn restore(&self, tree: &Worktree) -> impl Future<Output = Result<(), GitError>> + Send;

    /// What git ignores in the worktree: files, and folders (with `/` at the end) that hold nothing
    /// else. Not what [`Vcs::collect`] never takes, such as installed packages.
    fn ignored(
        &self,
        tree: &Worktree,
    ) -> impl Future<Output = Result<Vec<String>, GitError>> + Send;

    /// Removes these ignored files and folders from the worktree.
    fn remove_ignored(
        &self,
        tree: &Worktree,
        paths: &[String],
    ) -> impl Future<Output = Result<(), GitError>> + Send;

    /// The collected changes as a patch.
    fn diff(&self, tree: &Worktree) -> impl Future<Output = Result<String, GitError>> + Send;

    /// Makes one commit of the collected changes on top of the base, and gives its id.
    fn commit(
        &self,
        tree: &Worktree,
        message: &str,
    ) -> impl Future<Output = Result<String, GitError>> + Send;

    /// Brings the worktree's commit into the plan's branch.
    fn merge(
        &self,
        root: &Path,
        tree: &Worktree,
        branch: &PlanBranch,
    ) -> impl Future<Output = Result<Merged, GitError>> + Send;

    /// The worktree at `path`, when there is one, with the base it had last.
    fn open_worktree(
        &self,
        root: &Path,
        path: &Path,
    ) -> impl Future<Output = Result<Option<Worktree>, GitError>> + Send;

    /// Everything that is different in the worktree now, as a patch. Only looks: also while
    /// somebody works in there.
    fn peek(&self, tree: &Worktree) -> impl Future<Output = Result<String, GitError>> + Send;

    /// Keeps the files that are in the worktree now, also while somebody works in there. Only the
    /// worktree knows the commit, and it is forgotten with it. Ignored files, installed packages and
    /// repositories inside are not in it. But a file that was in `before` stays in it when it is
    /// ignored later, so that nothing is lost on the way back.
    ///
    /// `before` is the snapshot to compare with; without it, or when git does not have it any more,
    /// that is the base. When nothing changed since, `before` itself is given, without files.
    fn snapshot(
        &self,
        tree: &Worktree,
        before: Option<&str>,
    ) -> impl Future<Output = Result<Snapshot, GitError>> + Send;

    /// Puts the files of the worktree back to one of its snapshots, and gives the worktree with the
    /// base that this one was compared with. Nobody may work in there. What is ignored then stays as
    /// it is. What was ignored only until now is taken away, and comes back on the way to the snapshot
    /// `from`, which has the files as they are now. When it was interrupted, it can be done again.
    fn go_to(
        &self,
        tree: &Worktree,
        from: &str,
        snapshot: &str,
    ) -> impl Future<Output = Result<Worktree, GitError>> + Send;

    /// How the files of the commit `to` differ from those of the commit `from`.
    fn compare(
        &self,
        tree: &Worktree,
        from: &str,
        to: &str,
    ) -> impl Future<Output = Result<Vec<Change>, GitError>> + Send;

    /// What a commit changed, as a patch.
    fn show(
        &self,
        root: &Path,
        commit: &str,
    ) -> impl Future<Output = Result<String, GitError>> + Send;

    /// The files of a commit. Links and repositories inside the project are left out.
    fn files(
        &self,
        root: &Path,
        commit: &str,
    ) -> impl Future<Output = Result<Vec<CommittedFile>, GitError>> + Send;

    /// The text of these contents, each named by [`CommittedFile::id`], in the same order. `None`
    /// for one that is no text, is longer than `most` bytes, or is not on this computer.
    fn texts(
        &self,
        root: &Path,
        ids: &[String],
        most: u64,
    ) -> impl Future<Output = Result<Vec<Option<String>>, GitError>> + Send;

    /// Takes the last commit off the plan's branch, so that it ends with the one before. The commit is kept below `keep`.
    /// Refuses when the branch ends with something else, or when the commit is on another branch too. It is no error when
    /// that was done before.
    fn take_back(
        &self,
        root: &Path,
        branch: &PlanBranch,
        commit: &str,
        keep: &str,
    ) -> impl Future<Output = Result<(), GitError>> + Send;

    /// Puts a commit that was taken back on the plan's branch again.
    fn bring_back(
        &self,
        root: &Path,
        branch: &PlanBranch,
        commit: &str,
    ) -> impl Future<Output = Result<(), GitError>> + Send;

    /// Whether a commit is on one of the repository's branches. A commit nobody knows is on none.
    fn is_on_a_branch(
        &self,
        root: &Path,
        commit: &str,
    ) -> impl Future<Output = Result<bool, GitError>> + Send;

    /// Every address the repository's remotes push to.
    fn push_addresses(
        &self,
        root: &Path,
    ) -> impl Future<Output = Result<Vec<PushAddress>, GitError>> + Send;

    /// Removes a worktree. What is not in a commit is kept as [`Vcs::add_worktree`] does.
    fn remove_worktree(
        &self,
        root: &Path,
        path: &Path,
    ) -> impl Future<Output = Result<(), GitError>> + Send;

    /// Makes the repository forget its worktrees below `folder`, and keeps nothing of them. For folders that nobody
    /// works in: see [`remove_folder`], which goes first.
    fn forget_below(
        &self,
        root: &Path,
        folder: &Path,
    ) -> impl Future<Output = Result<(), GitError>> + Send;

    /// The commit that the person has checked out.
    fn head(&self, root: &Path) -> impl Future<Output = Result<String, GitError>> + Send;

    /// The state of the person's folder as a commit on no branch, for a task that starts from it: also what is not committed,
    /// but nothing ignored. Fails with [`GitError::FolderWaits`] when another branch is checked out there.
    fn begin_in_folder(
        &self,
        root: &Path,
        branch: &str,
    ) -> impl Future<Output = Result<String, GitError>> + Send;

    /// Writes the change of the worktree's commit into the person's folder, not committed. When the folder is not what the work
    /// began with, the work is put on top of what is there now and only that worktree is given, as [`Vcs::merge`] does.
    fn land(
        &self,
        root: &Path,
        tree: &Worktree,
        branch: &str,
        task: &str,
    ) -> impl Future<Output = Result<Merged, GitError>> + Send;

    /// Whether the commit of a task is in the person's folder. Finishes a landing that was interrupted.
    fn has_landed(
        &self,
        root: &Path,
        task: &str,
        commit: &str,
    ) -> impl Future<Output = Result<bool, GitError>> + Send;

    /// Takes the change of a task out of the person's folder again. Their own edits stay. The commit is kept.
    fn take_out_of_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> impl Future<Output = Result<(), GitError>> + Send;

    /// Puts a change that was taken out into the folder again.
    fn put_back_in_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> impl Future<Output = Result<(), GitError>> + Send;
}
