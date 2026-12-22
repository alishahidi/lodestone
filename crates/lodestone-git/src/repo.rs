//! [`Vcs`] with the `git` program.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::command::{failed, git, git_with_index, try_git, GitError};
use crate::{Change, ChangeKind, Merged, PlanBranch, Vcs, Worktree};

/// The mode git gives a repository inside a repository.
const REPOSITORY_MODE: &str = "160000";

/// Everything that changed, but not what tools install or cache, also when the project forgot to
/// ignore it.
const ADD: [&str; 5] = [
    "add",
    "--all",
    ".",
    ":(exclude,glob)**/node_modules/**",
    ":(exclude,glob)**/__pycache__/**",
];

/// Takes away new files, but not those that [`ADD`] leaves out or that are ignored.
const CLEAN: [&str; 6] = [
    "clean",
    "--quiet",
    "--force",
    "-d",
    "--exclude=node_modules",
    "--exclude=__pycache__",
];

/// How every patch is written: whole, and without the person's own tools and colours.
const PATCH: [&str; 5] = [
    "--patch",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--no-renames",
];

/// Gives each look at a worktree its own index file.
static LOOKS: AtomicU64 = AtomicU64::new(0);

/// The user's own `git`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Git;

impl Vcs for Git {
    async fn open_branch(&self, root: &Path, branch: &PlanBranch) -> Result<String, GitError> {
        require_own_repository(root).await?;
        let head = commit_at(root, "HEAD").await?.ok_or(GitError::NoCommit)?;
        // Found out now, and not after a task has spent its tokens.
        let identity = [
            "-c",
            "user.useConfigOnly=true",
            "var",
            "GIT_COMMITTER_IDENT",
        ];
        if !try_git(root, &identity, "").await?.ok {
            return Err(GitError::NoIdentity);
        }
        require_not_checked_out(root, branch).await?;
        let name = branch.full_name();
        if let Some(tip) = commit_at(root, &name).await? {
            return Ok(tip);
        }
        // The empty value at the end: only when there is still no such branch.
        git(root, &["update-ref", &name, &head, ""]).await?;
        Ok(head)
    }

    async fn add_worktree(
        &self,
        root: &Path,
        path: &Path,
        commit: &str,
    ) -> Result<Worktree, GitError> {
        self.remove_worktree(root, path).await?;
        let path_text = path.to_string_lossy();
        git(root, &["worktree", "add", "--detach", &path_text, commit]).await?;
        Ok(Worktree {
            path: path.to_owned(),
            base: commit.to_owned(),
        })
    }

    async fn collect(&self, tree: &Worktree) -> Result<Vec<Change>, GitError> {
        git(&tree.path, &ADD).await?;
        let args = [
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-renames",
            &tree.base,
        ];
        let parts = git(&tree.path, &args).await?.parts();
        // Each change is `:old-mode new-mode old-id new-id status`, then its path.
        Ok(parts
            .chunks_exact(2)
            .map(|pair| change(&pair[0], &pair[1]))
            .collect())
    }

    async fn restore(&self, tree: &Worktree) -> Result<(), GitError> {
        git(&tree.path, &["checkout-index", "--all", "--force"]).await?;
        git(&tree.path, &CLEAN).await?;
        Ok(())
    }

    async fn diff(&self, tree: &Worktree) -> Result<String, GitError> {
        Ok(git(&tree.path, &cached(tree)).await?.text())
    }

    async fn commit(&self, tree: &Worktree, message: &str) -> Result<String, GitError> {
        // Whatever was committed since the base becomes one commit with the rest.
        git(&tree.path, &["reset", "--soft", &tree.base]).await?;
        let args = ["commit", "--quiet", "--cleanup=whitespace", "--file=-"];
        let output = try_git(&tree.path, &args, message).await?;
        if !output.ok {
            return Err(failed(&args, &output));
        }
        head(&tree.path).await
    }

    async fn merge(
        &self,
        root: &Path,
        tree: &Worktree,
        branch: &PlanBranch,
    ) -> Result<Merged, GitError> {
        clean(&tree.path).await?;
        require_not_checked_out(root, branch).await?;
        let commit = head(&tree.path).await?;
        let name = branch.full_name();
        // Git moves the branch only when it still ends at the base.
        let advance = ["update-ref", &name, &commit, &tree.base];
        let output = try_git(root, &advance, "").await?;
        if output.ok {
            return Ok(Merged::Done(commit));
        }
        match commit_at(root, &name).await? {
            Some(tip) if tip != tree.base => rebase(tree, tip).await,
            _ => Err(failed(&advance, &output)),
        }
    }

    async fn open_worktree(
        &self,
        root: &Path,
        path: &Path,
        branch: &PlanBranch,
    ) -> Result<Option<Worktree>, GitError> {
        let known = worktrees(root).await?;
        if !path.exists() || !known.iter().any(|w| w.is_at(path)) {
            return Ok(None);
        }
        // It has no commit yet while it is being made.
        let args = ["merge-base", "HEAD", &branch.full_name()];
        let base = try_git(path, &args, "").await?;
        Ok(base.ok.then(|| Worktree {
            path: path.to_owned(),
            base: base.line(),
        }))
    }

    async fn peek(&self, tree: &Worktree) -> Result<String, GitError> {
        let place = git(&tree.path, &["rev-parse", "--git-path", "index"]).await?;
        let index = tree.path.join(place.line());
        let look = LOOKS.fetch_add(1, Ordering::Relaxed);
        let copy = index.with_file_name(format!("index.look-{}-{look}", std::process::id()));
        // A copy knows which files did not change, so git reads only the others.
        std::fs::copy(&index, &copy)?;
        let patch = async {
            git_with_index(&tree.path, &ADD, &copy).await?;
            git_with_index(&tree.path, &cached(tree), &copy).await
        };
        let patch = patch.await;
        if let Err(e) = std::fs::remove_file(&copy) {
            tracing::warn!(error = %e, "a copy of an index was not removed");
        }
        Ok(patch?.text())
    }

    async fn show(&self, root: &Path, commit: &str) -> Result<String, GitError> {
        let mut args = vec!["diff-tree", "--root", "--no-commit-id"];
        args.extend(PATCH);
        args.push(commit);
        Ok(git(root, &args).await?.text())
    }

    async fn is_on_a_branch(&self, root: &Path, commit: &str) -> Result<bool, GitError> {
        if commit_at(root, commit).await?.is_none() {
            // Also when there is no repository any more, and then nobody can tell.
            require_own_repository(root).await?;
            return Ok(false);
        }
        let args = [
            "for-each-ref",
            "--count=1",
            "--contains",
            commit,
            "refs/heads",
        ];
        Ok(!git(root, &args).await?.stdout.is_empty())
    }

    async fn remove_worktree(&self, root: &Path, path: &Path) -> Result<(), GitError> {
        let Some(known) = worktrees(root).await?.into_iter().find(|w| w.is_at(path)) else {
            return Ok(());
        };
        if path.exists() {
            unlock(path).await?;
            keep_what_is_left(root, path).await?;
        }
        let known = known.path.to_string_lossy();
        git(root, &["worktree", "remove", "--force", "--force", &known]).await?;
        Ok(())
    }
}

/// Compares the index with the base.
fn cached(tree: &Worktree) -> Vec<&str> {
    let mut args = vec!["diff", "--cached"];
    args.extend(PATCH);
    args.push(&tree.base);
    args
}

/// Puts the worktree's commit on top of `tip`.
async fn rebase(tree: &Worktree, tip: String) -> Result<Merged, GitError> {
    let args = ["rebase", "--quiet", "--onto", &tip, &tree.base];
    let output = try_git(&tree.path, &args, "").await?;
    if output.ok {
        return Ok(Merged::Moved(Worktree {
            path: tree.path.clone(),
            base: tip,
        }));
    }
    let unmerged = ["diff", "--name-only", "--diff-filter=U", "-z"];
    let files = git(&tree.path, &unmerged).await?.parts();
    if files.is_empty() {
        return Err(failed(&args, &output));
    }
    git(&tree.path, &["rebase", "--abort"]).await?;
    Ok(Merged::Conflict(files))
}

/// Takes away what is not in the last commit, such as files that a test run made.
async fn clean(path: &Path) -> Result<(), GitError> {
    git(path, &["reset", "--quiet", "--hard"]).await?;
    git(path, &["clean", "--quiet", "--force", "-d"]).await?;
    Ok(())
}

/// Takes away the lock that a killed git left. Nobody works in a worktree that is being removed.
async fn unlock(path: &Path) -> Result<(), GitError> {
    let lock = git(path, &["rev-parse", "--git-path", "index.lock"]).await?;
    match std::fs::remove_file(path.join(lock.line())) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Gives the state of a worktree a name, when no branch has it. The name keeps it from being
/// thrown away by git: a person may have worked in there.
async fn keep_what_is_left(root: &Path, path: &Path) -> Result<(), GitError> {
    git(path, &ADD).await?;
    let mut commit = head(path).await?;
    let state = git(path, &["write-tree"]).await?.line();
    let committed = git(path, &["rev-parse", "HEAD^{tree}"]).await?.line();
    if state != committed {
        let message = "What was left in a task's worktree";
        let args = ["commit-tree", &state, "-p", &commit, "-m", message];
        commit = git(path, &args).await?.line();
    } else {
        let holders = ["for-each-ref", "--count=1", "--contains", &commit];
        if !git(root, &holders).await?.stdout.is_empty() {
            return Ok(());
        }
    }
    let task = path.file_name().unwrap_or_default().to_string_lossy();
    let name = format!("refs/lodestone/left/{task}/{commit}");
    git(root, &["update-ref", &name, &commit]).await?;
    tracing::info!(name, "kept what was left in a worktree");
    Ok(())
}

fn change(raw: &str, path: &str) -> Change {
    let mut fields = raw.trim_start_matches(':').split(' ');
    let (_, mode) = (fields.next(), fields.next());
    let kind = match fields.next_back() {
        Some("A") => ChangeKind::Added,
        Some("D") => ChangeKind::Deleted,
        _ => ChangeKind::Modified,
    };
    Change {
        path: path.to_owned(),
        kind,
        is_repository: mode == Some(REPOSITORY_MODE),
    }
}

async fn head(path: &Path) -> Result<String, GitError> {
    Ok(git(path, &["rev-parse", "HEAD"]).await?.line())
}

/// The commit a name stands for, if there is one.
async fn commit_at(root: &Path, name: &str) -> Result<Option<String>, GitError> {
    let name = format!("{name}^{{commit}}");
    let output = try_git(root, &["rev-parse", "--verify", "--quiet", &name], "").await?;
    Ok(output.ok.then(|| output.line()))
}

/// The project must be a whole repository: a worktree and a commit always hold all of it.
async fn require_own_repository(root: &Path) -> Result<(), GitError> {
    let args = ["rev-parse", "--show-toplevel"];
    let output = try_git(root, &args, "").await?;
    if output.said().contains("not a git repository") {
        return Err(GitError::NoRepository);
    }
    if !output.ok {
        return Err(failed(&args, &output));
    }
    let top = PathBuf::from(output.line());
    if top.canonicalize()? != root.canonicalize()? {
        return Err(GitError::InsideRepository(top));
    }
    Ok(())
}

/// One entry of `git worktree list`.
struct Listed {
    path: PathBuf,
    branch: Option<String>,
}

impl Listed {
    /// Links in the way to a folder do not make it another one.
    fn is_at(&self, path: &Path) -> bool {
        let real = |p: &Path| {
            let parent = p.parent().and_then(|d| d.canonicalize().ok());
            parent.zip(p.file_name()).map(|(d, name)| d.join(name))
        };
        self.path == path || (real(path).is_some() && real(path) == real(&self.path))
    }
}

async fn worktrees(root: &Path) -> Result<Vec<Listed>, GitError> {
    let output = git(root, &["worktree", "list", "--porcelain", "-z"]).await?;
    let mut listed: Vec<Listed> = Vec::new();
    for part in output.parts() {
        if let Some(path) = part.strip_prefix("worktree ") {
            listed.push(Listed {
                path: path.into(),
                branch: None,
            });
        } else if let (Some(name), Some(last)) = (part.strip_prefix("branch "), listed.last_mut()) {
            last.branch = Some(name.to_owned());
        }
    }
    Ok(listed)
}

async fn require_not_checked_out(root: &Path, branch: &PlanBranch) -> Result<(), GitError> {
    let name = branch.full_name();
    let all = worktrees(root).await?;
    match all.into_iter().find(|w| w.branch.as_ref() == Some(&name)) {
        Some(w) => Err(GitError::CheckedOut {
            branch: branch.name().to_owned(),
            path: w.path,
        }),
        None => Ok(()),
    }
}
