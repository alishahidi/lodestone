//! [`Vcs`] with the `git` program.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use lodestone_domain::branches::is_shared;

use crate::command::{
    failed, git, git_with, look, path_of, repository_around, try_git, try_git_here, GitError,
    Output,
};
use crate::snapshot::{compare, go_to, snapshot, Look};
use crate::{
    Change, ChangeKind, CommittedFile, Merged, PlanBranch, PushAddress, Snapshot, Vcs, Worktree,
};

/// The mode git gives a repository inside a repository.
pub(crate) const REPOSITORY_MODE: &str = "160000";

/// The commit that a worktree's changes are compared with. Each worktree has its own.
pub(crate) const BASE: &str = "refs/worktree/lodestone-base";

/// The files as they were collected last. The index alone could change after that: a project's
/// check can run `git add`.
pub(crate) const COLLECTED: &str = "refs/worktree/lodestone-collected";

/// The new name of a `.git` that is in the way.
const SET_ASIDE: &str = "git-of-this-folder";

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
pub(crate) const CLEAN: [&str; 6] = [
    "clean",
    "--quiet",
    "--force",
    "-d",
    "--exclude=node_modules",
    "--exclude=__pycache__",
];

/// How every patch is written: whole, and whatever the person's own settings are.
const PATCH: [&str; 8] = [
    "--patch",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--no-renames",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--ignore-submodules=none",
];

/// The user's own `git`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Git;

impl Git {
    /// Those of the paths that git ignores in the folder and does not know yet. Only looks at names:
    /// it runs nothing that the repository's settings name.
    pub async fn ignored_of(&self, root: &Path, paths: &[String]) -> Result<Vec<String>, GitError> {
        let args = ["check-ignore", "-z", "--stdin"];
        // It also ends with an error when none is ignored.
        Ok(try_git(root, &args, &paths.join("\0")).await?.parts())
    }

    /// The commit that the person has checked out, and the last commit of each branch that is there, by its name. For
    /// questions that come again and again: it is quick, and gives up soon.
    pub async fn tips(
        &self,
        root: &Path,
        branches: &[PlanBranch],
    ) -> Result<(String, HashMap<String, String>), GitError> {
        let args = ["rev-parse", "--verify", "HEAD^{commit}"];
        let head = look(root, &args).await?;
        if !head.ok {
            return Err(failed(&args, &head));
        }
        let mut args = vec![
            "for-each-ref".to_owned(),
            "--format=%(objectname) %(refname:lstrip=2)".to_owned(),
        ];
        args.extend(branches.iter().map(PlanBranch::full_name));
        let found = look(root, &args).await?;
        if !found.ok {
            return Err(failed(&args, &found));
        }
        let text = found.text();
        let tips = text.lines().filter_map(|l| l.split_once(' '));
        let tips = tips.map(|(tip, name)| (name.to_owned(), tip.to_owned()));
        Ok((head.line(), tips.collect()))
    }

    /// Whether `commit` is in the history of `other`. A change that was only taken over with a new commit is not.
    pub async fn is_in(&self, root: &Path, commit: &str, other: &str) -> Result<bool, GitError> {
        let args = ["merge-base", "--is-ancestor", commit, other];
        let output = look(root, &args).await?;
        // "No" says nothing. A commit that cannot be read is no answer.
        if !output.ok && !output.said().is_empty() {
            return Err(failed(&args, &output));
        }
        Ok(output.ok)
    }
}

impl Vcs for Git {
    async fn open_branch(&self, root: &Path, branch: &PlanBranch) -> Result<String, GitError> {
        require_own_repository(root).await?;
        require_own_work(branch)?;
        let head = commit_at(root, "HEAD").await?.ok_or(GitError::NoCommit)?;
        // Found out now, and not after a task has spent its tokens.
        require_identity(root).await?;
        require_not_checked_out(root, branch).await?;
        let name = branch.full_name();
        if let Some(tip) = commit_at(root, &name).await? {
            return Ok(tip);
        }
        // The empty value at the end: only when there is still no such branch.
        git(root, &["update-ref", &name, &head, ""]).await?;
        Ok(head)
    }

    async fn catch_up(
        &self,
        root: &Path,
        branch: &PlanBranch,
        base: Option<&PlanBranch>,
    ) -> Result<String, GitError> {
        let tip = self.open_branch(root, branch).await?;
        let base = base.map_or_else(|| "HEAD".to_owned(), PlanBranch::full_name);
        let Some(newest) = commit_at(root, &base).await? else {
            return Ok(tip);
        };
        if newest == tip || !self.is_in(root, &tip, &newest).await? {
            return Ok(tip);
        }
        // Only when it still ends there.
        git(root, &["update-ref", &branch.full_name(), &newest, &tip]).await?;
        Ok(newest)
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
        git(path, &["update-ref", COLLECTED, "HEAD^{tree}"]).await?;
        git(path, &["update-ref", BASE, commit]).await?;
        Ok(Worktree {
            path: path.to_owned(),
            base: commit.to_owned(),
        })
    }

    async fn collect(&self, tree: &Worktree) -> Result<Vec<Change>, GitError> {
        let inner = add(&tree.path, &[]).await?;
        let state = git(&tree.path, &["write-tree"]).await?.line();
        git(&tree.path, &["update-ref", COLLECTED, &state]).await?;
        let args = [
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-renames",
            "--ignore-submodules=none",
            &tree.base,
        ];
        let found = changes(&git(&tree.path, &args).await?);
        Ok(found
            .into_iter()
            .chain(inner.into_iter().map(|path| Change {
                path: path.to_string_lossy().into_owned(),
                kind: ChangeKind::Added,
                is_repository: true,
            }))
            .collect())
    }

    async fn ignored(&self, tree: &Worktree) -> Result<Vec<String>, GitError> {
        let args = [
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ];
        let mut paths = git(&tree.path, &args).await?.parts();
        let installed = |p: &str| {
            p.split('/')
                .any(|part| matches!(part, "node_modules" | "__pycache__"))
        };
        paths.retain(|p| !installed(p));
        Ok(paths)
    }

    async fn remove_ignored(&self, tree: &Worktree, paths: &[String]) -> Result<(), GitError> {
        // Not all in one command: its line has a limit.
        for some in paths.chunks(200) {
            let mut args: Vec<String> = ["clean", "--quiet", "-ffdX", "--"].map(Into::into).into();
            args.extend(some.iter().map(|p| format!(":(literal){p}")));
            git(&tree.path, &args).await?;
        }
        Ok(())
    }

    async fn restore(&self, tree: &Worktree) -> Result<(), GitError> {
        git(&tree.path, &["read-tree", "--reset", COLLECTED]).await?;
        git(&tree.path, &["checkout-index", "--all", "--force"]).await?;
        git(&tree.path, &CLEAN).await?;
        Ok(())
    }

    async fn diff(&self, tree: &Worktree) -> Result<String, GitError> {
        patch(&tree.path, &cached(tree), &[]).await
    }

    async fn commit(&self, tree: &Worktree, message: &str) -> Result<String, GitError> {
        git(&tree.path, &["read-tree", "--reset", COLLECTED]).await?;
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
        require_own_work(branch)?;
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

    async fn open_worktree(&self, root: &Path, path: &Path) -> Result<Option<Worktree>, GitError> {
        let known = worktrees(root).await?;
        if !path.exists() || !known.iter().any(|w| w.is_at(path)) {
            return Ok(None);
        }
        // It has none yet while it is being made.
        let base = commit_at(path, BASE).await?;
        Ok(base.map(|base| Worktree {
            path: path.to_owned(),
            base,
        }))
    }

    async fn peek(&self, tree: &Worktree) -> Result<String, GitError> {
        let look = Look::at(tree).await?;
        add(&tree.path, &look.env()).await?;
        patch(&tree.path, &cached(tree), &look.env()).await
    }

    async fn snapshot(&self, tree: &Worktree, before: Option<&str>) -> Result<Snapshot, GitError> {
        snapshot(tree, before).await
    }

    async fn go_to(
        &self,
        tree: &Worktree,
        from: &str,
        snapshot: &str,
    ) -> Result<Worktree, GitError> {
        go_to(tree, from, snapshot).await
    }

    async fn compare(
        &self,
        tree: &Worktree,
        from: &str,
        to: &str,
    ) -> Result<Vec<Change>, GitError> {
        compare(tree, from, to).await
    }

    async fn show(&self, root: &Path, commit: &str) -> Result<String, GitError> {
        let mut args = vec!["diff-tree", "--root", "--no-commit-id"];
        args.extend(PATCH);
        args.push(commit);
        patch(root, &args, &[]).await
    }

    async fn files(&self, root: &Path, commit: &str) -> Result<Vec<CommittedFile>, GitError> {
        let args = ["ls-tree", "-r", "-z", "--full-tree", commit];
        let parts = git(root, &args).await?.parts();
        Ok(parts.iter().filter_map(|p| committed(p)).collect())
    }

    async fn texts(
        &self,
        root: &Path,
        ids: &[String],
        most: u64,
    ) -> Result<Vec<Option<String>>, GitError> {
        let sizes = about(root, "--batch-check", ids.iter()).await?;
        let sizes = String::from_utf8_lossy(&sizes);
        // "id blob 12", or "id missing".
        let is_short = |line: &str| {
            let size = line.rsplit(' ').next().and_then(|s| s.parse::<u64>().ok());
            size.is_some_and(|size| size <= most)
        };
        let short: Vec<bool> = sizes.lines().map(is_short).collect();
        let is_read = |n: usize| short.get(n) == Some(&true);
        let read = ids.iter().enumerate().filter(|(n, _)| is_read(*n));
        let texts = about(root, "--batch", read.map(|(_, id)| id)).await?;
        let mut rest = texts.as_slice();
        let text = |n| is_read(n).then(|| next_text(&mut rest)).flatten();
        Ok((0..ids.len()).map(text).collect())
    }

    async fn take_back(
        &self,
        root: &Path,
        branch: &PlanBranch,
        commit: &str,
        keep: &str,
    ) -> Result<(), GitError> {
        let name = branch.full_name();
        let others = [
            "for-each-ref",
            "--format=%(refname)",
            "--contains",
            commit,
            "refs/heads",
            "refs/remotes",
        ];
        let others = git(root, &others).await?;
        let others = String::from_utf8_lossy(&others.stdout).into_owned();
        let others = others.lines().filter(|other| *other != name);
        let others: Vec<_> = others
            .map(|o| o.trim_start_matches("refs/heads/"))
            .map(|o| o.trim_start_matches("refs/remotes/").to_owned())
            .collect();
        if !others.is_empty() {
            return Err(GitError::Elsewhere(others));
        }
        let kept = format!("refs/lodestone/left/{keep}/{commit}");
        git(root, &["update-ref", &kept, commit]).await?;
        move_by_one(root, branch, commit, false).await
    }

    async fn bring_back(
        &self,
        root: &Path,
        branch: &PlanBranch,
        commit: &str,
    ) -> Result<(), GitError> {
        move_by_one(root, branch, commit, true).await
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

    async fn push_addresses(&self, root: &Path) -> Result<Vec<PushAddress>, GitError> {
        let args = ["config", "-z", "--get-regexp", r"^remote\..*\.(push)?url$"];
        // Without a remote this is no success.
        let found = try_git(root, &args, "").await?.parts();
        let read = |entry: &String| {
            let (key, url) = entry.split_once('\n')?;
            Some(PushAddress {
                url: url.to_owned(),
                only_push: key.ends_with(".pushurl"),
            })
        };
        Ok(found.iter().filter_map(read).collect())
    }

    async fn remove_worktree(&self, root: &Path, path: &Path) -> Result<(), GitError> {
        let Some(known) = worktrees(root).await?.into_iter().find(|w| w.is_at(path)) else {
            return Ok(());
        };
        if path.exists() {
            link_again(root, path).await?;
            unlock(path).await?;
            keep_what_is_left(root, path).await?;
        }
        let known = known.path.to_string_lossy();
        git(root, &["worktree", "remove", "--force", "--force", &known]).await?;
        Ok(())
    }

    async fn forget_below(&self, root: &Path, folder: &Path) -> Result<(), GitError> {
        let real = real_path(folder);
        let is_below = |w: &Listed| w.path.starts_with(folder) || w.path.starts_with(&real);
        for known in worktrees(root).await?.into_iter().filter(is_below) {
            let path = known.path.to_string_lossy();
            git(root, &["worktree", "remove", "--force", "--force", &path]).await?;
        }
        Ok(())
    }

    async fn head(&self, root: &Path) -> Result<String, GitError> {
        head(root).await
    }

    async fn begin_in_folder(&self, root: &Path, branch: &str) -> Result<String, GitError> {
        self.begin(root, branch).await
    }

    async fn land(
        &self,
        root: &Path,
        tree: &Worktree,
        branch: &str,
        task: &str,
    ) -> Result<Merged, GitError> {
        self.put_in_folder(root, tree, branch, task).await
    }

    async fn has_landed(&self, root: &Path, task: &str, commit: &str) -> Result<bool, GitError> {
        self.is_in_folder(root, task, commit).await
    }

    async fn take_out_of_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        self.take_out(root, branch, task, commit).await
    }

    async fn put_back_in_folder(
        &self,
        root: &Path,
        branch: &str,
        task: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        self.put_back(root, branch, task, commit).await
    }
}

/// Fails when git does not know whose commits it makes.
pub(crate) async fn require_identity(root: &Path) -> Result<(), GitError> {
    let identity = [
        "-c",
        "user.useConfigOnly=true",
        "var",
        "GIT_COMMITTER_IDENT",
    ];
    match try_git(root, &identity, "").await?.ok {
        true => Ok(()),
        false => Err(GitError::NoIdentity),
    }
}

/// The path without links in the way, also when the end of it is not there.
fn real_path(path: &Path) -> PathBuf {
    let there = path
        .ancestors()
        .find_map(|a| Some((a, a.canonicalize().ok()?)));
    match there.and_then(|(a, real)| Some(real.join(path.strip_prefix(a).ok()?))) {
        Some(real) => real,
        None => path.to_owned(),
    }
}

/// Adds everything that changed to the index, but no repository inside the project, and gives the
/// paths of those. Git would keep only their commit id, and fails for one without a commit.
pub(crate) async fn add(path: &Path, env: &[(&str, &OsStr)]) -> Result<Vec<PathBuf>, GitError> {
    let others = ["ls-files", "--others", "--exclude-standard", "-z"];
    let others = git_with(path, &others, env).await?;
    // Of all that is new, only a repository is named as a folder.
    let inner: Vec<PathBuf> = others
        .raw_parts()
        .filter_map(|p| p.strip_suffix(b"/").map(path_of))
        .filter(|p| !p.iter().any(|part| part == "node_modules"))
        .collect();
    let mut args = ADD.map(OsString::from).to_vec();
    args.extend(inner.iter().map(|p| {
        let mut left_out = OsString::from(":(exclude,literal)");
        left_out.push(p);
        left_out
    }));
    let copies = crate::copies::copied(path);
    if !copies.is_empty() {
        // A session can have added them itself, or have changed what git ignores.
        let mut out = [
            "rm",
            "--cached",
            "--quiet",
            "--force",
            "--ignore-unmatch",
            "--",
        ]
        .map(OsString::from)
        .to_vec();
        let all = copies.iter();
        out.extend(all.map(|c| OsString::from(format!(":(literal){c}"))));
        git_with(path, &out, env).await?;
        // Git refuses to leave out by name what it ignores anyway.
        let asked = ["check-ignore", "--no-index", "-z", "--stdin"];
        let ignored = try_git(path, &asked, &copies.join("\0")).await?.parts();
        let open = copies.iter().filter(|c| !ignored.contains(c));
        args.extend(open.map(|c| OsString::from(format!(":(exclude,literal){c}"))));
    }
    git_with(path, &args, env).await?;
    Ok(inner)
}

/// Runs a command that writes a patch. The repository's attributes do not count: they could hide a
/// change from the people and the reviewer who look at it.
pub(crate) async fn patch(
    folder: &Path,
    args: &[&str],
    env: &[(&str, &OsStr)],
) -> Result<String, GitError> {
    let nothing = git(folder, &["hash-object", "-t", "tree", "--stdin"]).await?;
    let nothing = nothing.line();
    let env = [env, &[("GIT_ATTR_SOURCE", OsStr::new(&nothing))]].concat();
    Ok(git_with(folder, args, &env).await?.text())
}

/// Compares the index with the base.
pub(crate) fn cached(tree: &Worktree) -> Vec<&str> {
    let mut args = vec!["diff", "--cached"];
    args.extend(PATCH);
    args.push(&tree.base);
    args
}

/// Puts the worktree's commit on top of `tip`.
pub(crate) async fn rebase(tree: &Worktree, tip: String) -> Result<Merged, GitError> {
    let args = ["rebase", "--quiet", "--onto", &tip, &tree.base];
    let output = try_git(&tree.path, &args, "").await?;
    if output.ok {
        git(&tree.path, &["update-ref", BASE, &tip]).await?;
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
pub(crate) async fn clean(path: &Path) -> Result<(), GitError> {
    git(path, &["reset", "--quiet", "--hard"]).await?;
    git(path, &["clean", "--quiet", "--force", "-d"]).await?;
    Ok(())
}

/// Makes a folder a worktree again whose `.git` file was removed or replaced.
async fn link_again(root: &Path, path: &Path) -> Result<(), GitError> {
    let link = path.join(".git");
    if link.is_file() {
        return Ok(());
    }
    if link.exists() {
        std::fs::rename(&link, path.join(SET_ASIDE))?;
    }
    // It also complains about other worktrees. What follows fails when this one is not right.
    try_git(root, &["worktree", "repair"], "").await?;
    Ok(())
}

/// Takes away the lock that a killed git left. Nobody works in a worktree that is being removed.
pub(crate) async fn unlock(path: &Path) -> Result<(), GitError> {
    let lock = git(path, &["rev-parse", "--git-path", "index.lock"]).await?;
    match std::fs::remove_file(path.join(lock.line())) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Gives the state of a worktree a name, when no branch has it. The name keeps it from being
/// thrown away by git: a person may have worked in there.
async fn keep_what_is_left(root: &Path, path: &Path) -> Result<(), GitError> {
    // The files of repositories inside are kept too, and what they knew.
    for inner in add(path, &[]).await? {
        let inner = path.join(inner);
        std::fs::rename(inner.join(".git"), inner.join(SET_ASIDE))?;
    }
    add(path, &[]).await?;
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

/// One line of `git ls-tree --long`: `mode type id size`, a tab, and the path.
fn committed(line: &str) -> Option<CommittedFile> {
    let (facts, path) = line.split_once('\t')?;
    let mut facts = facts.split_whitespace();
    let (mode, _, id) = (facts.next()?, facts.next()?, facts.next()?);
    // 120000 is a link, 160000 a repository.
    mode.starts_with("100").then(|| CommittedFile {
        path: path.to_owned(),
        id: id.to_owned(),
    })
}

/// What `git cat-file` says about these objects, as far as they are on this computer.
async fn about(
    root: &Path,
    what: &str,
    ids: impl Iterator<Item = &String>,
) -> Result<Vec<u8>, GitError> {
    let asked: String = ids.map(|id| format!("{id}\n")).collect();
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let args = ["cat-file", what];
    let output = try_git_here(root, &args, &asked).await?;
    if output.ok {
        return Ok(output.stdout);
    }
    Err(failed(&args, &output))
}

/// Takes the next object from what `git cat-file --batch` gave: a line that ends with the size,
/// then the content and a line break. A missing object has only a line.
fn next_text(rest: &mut &[u8]) -> Option<String> {
    let end = rest.iter().position(|b| *b == b'\n')?;
    let line = String::from_utf8_lossy(&rest[..end]).into_owned();
    *rest = &rest[end + 1..];
    let size: usize = line.rsplit(' ').next()?.parse().ok()?;
    let content = rest.get(..size)?;
    *rest = rest.get(size + 1..).unwrap_or_default();
    let text = String::from_utf8(content.to_vec()).ok()?;
    (!text.contains('\0')).then_some(text)
}

/// Reads what `git diff --raw -z` and `git diff-tree --raw -z` say.
pub(crate) fn changes(output: &Output) -> Vec<Change> {
    // Each change is `:old-mode new-mode old-id new-id status`, then its path.
    let parts = output.parts();
    let read = parts.chunks_exact(2).map(|p| change(&p[0], &p[1]));
    read.collect()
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

pub(crate) async fn head(path: &Path) -> Result<String, GitError> {
    Ok(git(path, &["rev-parse", "HEAD"]).await?.line())
}

/// The commit a name stands for, if there is one.
pub(crate) async fn commit_at(root: &Path, name: &str) -> Result<Option<String>, GitError> {
    let name = format!("{name}^{{commit}}");
    let output = try_git(root, &["rev-parse", "--verify", "--quiet", &name], "").await?;
    Ok(output.ok.then(|| output.line()))
}

/// The work of a task never goes right onto a branch that a team shares. Such a branch only gets work by a merge that the
/// user asked for.
fn require_own_work(branch: &PlanBranch) -> Result<(), GitError> {
    match is_shared(branch.name()) {
        true => Err(GitError::Refused(format!(
            "Tasks do not write to {} directly. Choose a branch of their own, and merge it when you like the work.",
            branch.name()
        ))),
        false => Ok(()),
    }
}

/// The project must be a whole repository: a worktree and a commit always hold all of it.
pub(crate) async fn require_own_repository(root: &Path) -> Result<(), GitError> {
    let output = repository_around(root).await?;
    if output.said().contains("not a git repository") {
        return Err(GitError::NoRepository);
    }
    if !output.ok {
        return Err(failed(&["rev-parse"], &output));
    }
    let top = PathBuf::from(output.line());
    if top.canonicalize()? != root.canonicalize()? {
        return Err(GitError::InsideRepository(top));
    }
    Ok(())
}

/// One entry of `git worktree list`.
pub(crate) struct Listed {
    pub(crate) path: PathBuf,
    pub(crate) branch: Option<String>,
}

impl Listed {
    /// Links in the way to a folder do not make it another one.
    pub(crate) fn is_at(&self, path: &Path) -> bool {
        let real = |p: &Path| {
            let parent = p.parent().and_then(|d| d.canonicalize().ok());
            parent.zip(p.file_name()).map(|(d, name)| d.join(name))
        };
        self.path == path || (real(path).is_some() && real(path) == real(&self.path))
    }
}

pub(crate) async fn worktrees(root: &Path) -> Result<Vec<Listed>, GitError> {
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

/// Moves the branch from the commit before this one to it, or back. Nothing happens when it is there already.
async fn move_by_one(
    root: &Path,
    branch: &PlanBranch,
    commit: &str,
    forward: bool,
) -> Result<(), GitError> {
    require_not_checked_out(root, branch).await?;
    let moved_on = || GitError::MovedOn {
        branch: branch.name().to_owned(),
    };
    let name = branch.full_name();
    let before = commit_at(root, &format!("{commit}^")).await?;
    let before = before.ok_or_else(moved_on)?;
    let (from, to) = match forward {
        true => (before.as_str(), commit),
        false => (commit, before.as_str()),
    };
    let tip = commit_at(root, &name).await?;
    if tip.as_deref() == Some(to) {
        return Ok(());
    }
    // Git moves the branch only when it still ends there.
    match try_git(root, &["update-ref", &name, to, from], "")
        .await?
        .ok
    {
        true => Ok(()),
        false => Err(moved_on()),
    }
}

pub(crate) async fn require_not_checked_out(
    root: &Path,
    branch: &PlanBranch,
) -> Result<(), GitError> {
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
