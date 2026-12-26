//! A merge that is made and looked at before its branch gets it. Until it lands, no branch, no file and no index changes.

use std::path::Path;

use lodestone_domain::walk::{BroughtFile, FileChange};

use crate::command::{git, GitError};
use crate::merge::{advance, commit, ends, join, read_all, require_ready};
use crate::repo::{commit_at, require_own_repository};
use crate::{Clash, Git, PlanBranch, Source};

/// What came of preparing a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prepared {
    /// The branch has all of it already.
    Nothing,
    /// The merge is a commit on no branch.
    Ready(PreparedMerge),
    /// The user has to decide first.
    Clash(Clash),
}

/// A merge that no branch has yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedMerge {
    /// Where the branch ended that gets it.
    pub ours: String,
    /// The commit that is brought in.
    pub theirs: String,
    /// The merge itself.
    pub commit: String,
}

/// Keeps git from clearing the commit away while nobody has it.
fn held(commit: &str) -> String {
    format!("refs/lodestone/prepared/{commit}")
}

impl Git {
    /// Makes the merge of `source` into `base` without giving it to the branch.
    pub async fn prepare_merge(
        &self,
        root: &Path,
        source: &Source,
        base: &PlanBranch,
    ) -> Result<Prepared, GitError> {
        require_own_repository(root).await?;
        let (ours, theirs) = ends(root, source, base).await?;
        if self.is_in(root, &theirs, &ours).await? {
            return Ok(Prepared::Nothing);
        }
        let new = if self.is_in(root, &ours, &theirs).await? {
            theirs.clone()
        } else {
            let joined = join(root, &ours, &theirs).await?;
            if !joined.open.is_empty() {
                let files = read_all(root, &joined.open).await?;
                return Ok(Prepared::Clash(Clash {
                    ours,
                    theirs,
                    files,
                }));
            }
            commit(root, &joined.tree, source, &ours, &theirs).await?
        };
        self.hold_merge(root, &new).await?;
        Ok(Prepared::Ready(PreparedMerge {
            ours,
            theirs,
            commit: new,
        }))
    }

    /// Keeps a prepared merge until it lands or is let go.
    pub async fn hold_merge(&self, root: &Path, commit: &str) -> Result<(), GitError> {
        git(root, &["update-ref", &held(commit), commit]).await?;
        Ok(())
    }

    /// Forgets a prepared merge. Does nothing when it is not held.
    pub async fn let_go_merge(&self, root: &Path, commit: &str) -> Result<(), GitError> {
        let name = held(commit);
        if commit_at(root, &name).await?.is_some() {
            git(root, &["update-ref", "-d", &name]).await?;
        }
        Ok(())
    }

    /// Gives a prepared merge to its branch, which must still end with `ours`. A second time changes nothing.
    pub async fn land_merge(
        &self,
        root: &Path,
        base: &PlanBranch,
        ours: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        require_own_repository(root).await?;
        let Some(end) = commit_at(root, &base.full_name()).await? else {
            return Err(GitError::Refused(format!(
                "There is no branch {} any more.",
                base.name()
            )));
        };
        if !self.is_in(root, commit, &end).await? {
            if end != ours {
                return Err(GitError::MovedOn {
                    branch: base.name().to_owned(),
                });
            }
            require_ready(root, base).await?;
            advance(root, base, ours, commit).await?;
        }
        self.let_go_merge(root, commit).await
    }

    /// The Markdown files of a project: those that git has, and new ones that it does not ignore.
    pub async fn markdown_files(&self, root: &Path) -> Result<Vec<String>, GitError> {
        let args = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "*.md",
        ];
        Ok(git(root, &args).await?.parts())
    }

    /// What differs between two commits, as a patch.
    pub async fn change_between(
        &self,
        root: &Path,
        old: &str,
        new: &str,
    ) -> Result<String, GitError> {
        let args = ["diff-tree", "-p", "--no-color", "--no-ext-diff", old, new];
        Ok(git(root, &args).await?.text())
    }

    /// The files that differ between two commits, as git counts them.
    pub async fn brought_files(
        &self,
        root: &Path,
        old: &str,
        new: &str,
    ) -> Result<Vec<BroughtFile>, GitError> {
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--name-status",
            old,
            new,
        ];
        let names = git(root, &args).await?.parts();
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--numstat",
            old,
            new,
        ];
        let counts = git(root, &args).await?.parts();
        let count_of = |path: &str| {
            let mut found = counts.iter().filter_map(|line| {
                let mut parts = line.splitn(3, '\t');
                let (added, removed, name) = (parts.next()?, parts.next()?, parts.next()?);
                // Files that are no text have "-" instead of numbers.
                let number = |text: &str| text.parse().unwrap_or(0);
                (name == path).then(|| (number(added), number(removed)))
            });
            found.next().unwrap_or_default()
        };
        let files = names.chunks_exact(2).map(|pair| {
            let (added, removed) = count_of(&pair[1]);
            let change = match pair[0].as_str() {
                "A" => FileChange::New,
                "D" => FileChange::Deleted,
                _ => FileChange::Changed,
            };
            BroughtFile::new(&pair[1], change, added, removed)
        });
        Ok(files.collect())
    }
}
