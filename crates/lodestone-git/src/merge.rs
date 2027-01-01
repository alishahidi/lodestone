//! Merges that the user clicked: also those where two sides changed the same lines, and the way back.
//!
//! Until all of a merge is decided, nothing is written: no branch, no file and no index changes. A merge names the two
//! commits it is about, and is refused when one of them moved meanwhile.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use lodestone_domain::conflicts::{Conflict, ConflictPlace, Decision, Part, Pick};

use crate::command::{failed, git, git_told, git_with, run_for_user, try_git, GitError, Output};
use crate::repo::{commit_at, require_own_repository, worktrees, REPOSITORY_MODE};
use crate::{Git, PlanBranch};

/// Longer than any line of such signs that somebody writes, so a sign is never taken for a part of the file.
const SIGNS: usize = 43;

/// Longest file whose places are shown one by one.
const MOST_BYTES: u64 = 1_000_000;

/// Gives each merge an index of its own.
static INDEXES: AtomicU64 = AtomicU64::new(0);

/// What a merge brings in: a branch of this computer, or one as a remote has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The whole name, such as `refs/heads/feat/rates`.
    full: String,
    /// How people call it.
    name: String,
}

impl Source {
    /// A branch of this computer.
    pub fn branch(branch: &PlanBranch) -> Self {
        Self {
            full: branch.full_name(),
            name: branch.name().to_owned(),
        }
    }

    /// A branch as this remote had it when git asked last.
    pub fn remote(remote: &str, branch: &PlanBranch) -> Self {
        Self {
            full: format!("refs/remotes/{remote}/{}", branch.name()),
            name: format!("{remote}/{}", branch.name()),
        }
    }

    /// How people call it.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Two branches that changed the same lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    /// The commit that the branch ends with which gets the merge.
    pub ours: String,
    /// The commit that is brought in.
    pub theirs: String,
    /// The files that git could not join by itself.
    pub files: Vec<Conflict>,
}

/// What came of a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeTry {
    /// The branch ends with this commit now.
    Done(String),
    /// Nothing changed. The user has to decide first.
    Clash(Clash),
}

fn refused<T>(why: impl Into<String>) -> Result<T, GitError> {
    Err(GitError::Refused(why.into()))
}

/// Where a merge into this branch began, and where it ended. One name cannot be a folder and a file, so `/` is replaced.
fn noted(branch: &str) -> (String, String) {
    let name = branch.replace('%', "%25").replace('/', "%2F");
    let place = |what: &str| format!("refs/lodestone/merged/{what}/{name}");
    (place("before"), place("after"))
}

/// One version of a file in a conflict.
#[derive(Debug, Clone)]
struct Version {
    mode: String,
    id: String,
}

/// A path that git could not join, with the version both sides began with, and those of the two sides.
#[derive(Debug, Default)]
pub(crate) struct Unjoined {
    path: String,
    versions: [Option<Version>; 3],
}

/// The tree that git made of two commits, and what it could not join.
pub(crate) struct Joined {
    pub(crate) tree: String,
    pub(crate) open: Vec<Unjoined>,
}

impl Git {
    /// Merges `source` into `base`. All of it is tried out without touching anything first. Changes nothing when the user has
    /// changes in a folder with `base` that are not committed, or when `base` moved meanwhile.
    pub async fn merge_source(
        &self,
        root: &Path,
        source: &Source,
        base: &PlanBranch,
    ) -> Result<MergeTry, GitError> {
        require_own_repository(root).await?;
        let (ours, theirs) = ends(root, source, base).await?;
        if self.is_in(root, &theirs, &ours).await? {
            return Ok(MergeTry::Done(ours));
        }
        require_ready(root, base).await?;
        if self.is_in(root, &ours, &theirs).await? {
            advance(root, base, &ours, &theirs).await?;
            return Ok(MergeTry::Done(theirs));
        }
        let joined = join(root, &ours, &theirs).await?;
        if !joined.open.is_empty() {
            let files = read_all(root, &joined.open).await?;
            return Ok(MergeTry::Clash(Clash {
                ours,
                theirs,
                files,
            }));
        }
        let new = commit(root, &joined.tree, source, &ours, &theirs).await?;
        advance(root, base, &ours, &new).await?;
        Ok(MergeTry::Done(new))
    }

    /// Finishes a merge with what the user decided about every place. The two sides must still end where they did when the
    /// user looked.
    pub async fn merge_decided(
        &self,
        root: &Path,
        source: &Source,
        base: &PlanBranch,
        seen: (&str, &str),
        decisions: &[Decision],
    ) -> Result<String, GitError> {
        require_own_repository(root).await?;
        let (ours, theirs) = ends(root, source, base).await?;
        if seen != (ours.as_str(), theirs.as_str()) {
            return refused(format!(
                "{} or {} got new commits since you began. Begin the merge again. Nothing was merged.",
                source.name,
                base.name()
            ));
        }
        require_ready(root, base).await?;
        let tree = decided(root, &ours, &theirs, decisions).await?;
        let new = commit(root, &tree, source, &ours, &theirs).await?;
        advance(root, base, &ours, &new).await?;
        Ok(new)
    }

    /// A commit on no branch with the merge as it is decided, to try the project's checks on it.
    pub async fn merge_to_try(
        &self,
        root: &Path,
        source: &Source,
        seen: (&str, &str),
        decisions: &[Decision],
    ) -> Result<String, GitError> {
        let tree = decided(root, seen.0, seen.1, decisions).await?;
        commit(root, &tree, source, seen.0, seen.1).await
    }

    /// Asks the remote for its newest branches. Changes no branch of this computer and no file.
    pub async fn fetch(&self, root: &Path, remote: &str) -> Result<(), GitError> {
        let args = [
            "fetch",
            "--quiet",
            "--no-recurse-submodules",
            "--no-auto-maintenance",
            "--",
            remote,
        ];
        let output = run_for_user(root, &args, b"").await?;
        match output.ok {
            true => Ok(()),
            false => Err(failed(&args, &output)),
        }
    }

    /// The last merge into a branch, when it can be undone: the branch still ends with it, and no remote has it in
    /// this branch.
    pub async fn undoable_merge(
        &self,
        root: &Path,
        branch: &PlanBranch,
    ) -> Result<Option<String>, GitError> {
        let (_, after) = noted(branch.name());
        let Some(end) = commit_at(root, &after).await? else {
            return Ok(None);
        };
        if commit_at(root, &branch.full_name()).await?.as_ref() != Some(&end) {
            return Ok(None);
        }
        // Only this branch there counts: a merge that just moved the branch on ends with a commit of the other one.
        for remote in git(root, &["remote"]).await?.text().lines() {
            let there = format!("refs/remotes/{remote}/{}", branch.name());
            if commit_at(root, &there).await?.is_some() && self.is_in(root, &end, &there).await? {
                return Ok(None);
            }
        }
        Ok(Some(end))
    }

    /// Undoes the last merge into a branch. The merge keeps a name, and what is not committed in the folder stays. When that is
    /// not possible, nothing changes.
    pub async fn undo_merge(
        &self,
        root: &Path,
        branch: &PlanBranch,
        merge: &str,
    ) -> Result<(), GitError> {
        if self.undoable_merge(root, branch).await?.as_deref() != Some(merge) {
            return refused(format!(
                "{} has newer commits, or the merge was pushed already. Nothing was undone.",
                branch.name()
            ));
        }
        let (before, after) = noted(branch.name());
        let Some(old) = commit_at(root, &before).await? else {
            return refused("It is not known any more what was there before. Nothing was undone.");
        };
        let is_here = is_checked_out(root, branch).await?;
        if is_here {
            require_whole(root, branch).await?;
            if let Some(what) = self.folder(root).await?.middle {
                return refused(format!(
                    "Your folder is in the middle of {what}. End it there first. Nothing was undone."
                ));
            }
            require_free(root, merge, &old).await?;
        }
        let kept = format!("refs/lodestone/left/merges/{merge}");
        git(root, &["update-ref", &kept, merge]).await?;
        if is_here {
            // Refuses before it writes anything when a file that has to change was edited.
            let args = ["read-tree", "-m", "-u", merge, &old];
            let output = try_git(root, &args, "").await?;
            if !output.ok {
                return refused(format!(
                    "The merge changed files that you edited since, so it was not undone. Commit your changes first. {}",
                    output.said()
                ));
            }
        }
        let name = branch.full_name();
        let moved = try_git(root, &["update-ref", &name, &old, merge], "").await?;
        if !moved.ok {
            if is_here {
                git(root, &["read-tree", "-m", "-u", &old, merge]).await?;
            }
            return Err(GitError::MovedOn {
                branch: branch.name().to_owned(),
            });
        }
        for name in [before, after] {
            git(root, &["update-ref", "-d", &name]).await?;
        }
        Ok(())
    }
}

/// Where the two sides of a merge end now.
pub(crate) async fn ends(
    root: &Path,
    source: &Source,
    base: &PlanBranch,
) -> Result<(String, String), GitError> {
    let Some(theirs) = commit_at(root, &source.full).await? else {
        return refused(format!("There is no branch {} any more.", source.name));
    };
    let Some(ours) = commit_at(root, &base.full_name()).await? else {
        return refused(format!(
            "There is no branch {} in this project.",
            base.name()
        ));
    };
    Ok((ours, theirs))
}

/// Whether the project's own folder has this branch. Fails when another folder has it.
async fn is_checked_out(root: &Path, branch: &PlanBranch) -> Result<bool, GitError> {
    let name = branch.full_name();
    let all = worktrees(root).await?;
    match all.into_iter().find(|w| w.branch.as_ref() == Some(&name)) {
        Some(folder) if !folder.is_at(root) => Err(GitError::CheckedOut {
            branch: branch.name().to_owned(),
            path: folder.path,
        }),
        found => Ok(found.is_some()),
    }
}

pub(crate) async fn require_ready(root: &Path, base: &PlanBranch) -> Result<(), GitError> {
    match is_checked_out(root, base).await? {
        true => require_clean(root, base).await,
        false => Ok(()),
    }
}

async fn require_whole(root: &Path, base: &PlanBranch) -> Result<(), GitError> {
    let sparse = ["config", "--bool", "core.sparseCheckout"];
    if try_git(root, &sparse, "").await?.line() == "true" {
        return refused(format!(
            "Your folder has only a part of the project checked out. Do this with {} there yourself.",
            base.name()
        ));
    }
    Ok(())
}

/// Refuses while the user's folder has changes that are not committed, or is in the middle of something.
async fn require_clean(root: &Path, base: &PlanBranch) -> Result<(), GitError> {
    require_whole(root, base).await?;
    if let Some(what) = Git.folder(root).await?.middle {
        return refused(format!(
            "Your folder is in the middle of {what}. End it there first. Nothing changed."
        ));
    }
    let args = [
        "status",
        "--porcelain",
        "--untracked-files=no",
        "--ignore-submodules=none",
    ];
    if !git(root, &args).await?.stdout.is_empty() {
        return refused(format!(
            "Your folder has changes in {} that are not committed. Commit them, then try again. Nothing changed.",
            base.name()
        ));
    }
    Ok(())
}

/// Refuses when a file that comes back would take the place of one that git does not know, also of an ignored one.
async fn require_free(root: &Path, from: &str, to: &str) -> Result<(), GitError> {
    let args = [
        "diff-tree",
        "-r",
        "-z",
        "--name-only",
        "--no-renames",
        "--diff-filter=A",
        from,
        to,
    ];
    let output = git(root, &args).await?;
    for path in output.raw_parts().map(crate::command::path_of) {
        // A file can also stand where its folder comes back.
        let is_file = |p: &Path| p.symlink_metadata().is_ok_and(|m| !m.is_dir());
        let mut above = path
            .ancestors()
            .skip(1)
            .filter(|a| !a.as_os_str().is_empty());
        let is_below_file = above.any(|a| is_file(&root.join(a)));
        if is_below_file || root.join(&path).symlink_metadata().is_ok() {
            return refused(format!(
                "Your own file {} is in the way. Move it first. Nothing was undone.",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Moves a branch on to a commit that has all of it, and the files with it when it is checked out. Notes the way back.
pub(crate) async fn advance(
    root: &Path,
    base: &PlanBranch,
    old: &str,
    new: &str,
) -> Result<(), GitError> {
    let name = base.full_name();
    if is_checked_out(root, base).await? {
        // Refuses when a file of the user is in the way, also one that git ignores.
        let args = [
            "merge",
            "--ff-only",
            "--quiet",
            "--no-autostash",
            "--no-overwrite-ignore",
            new,
        ];
        let output = try_git(root, &args, "").await?;
        if !output.ok {
            return refused(format!(
                "Git did not merge it, and nothing changed. {}",
                output.said()
            ));
        }
    } else if !try_git(root, &["update-ref", &name, new, old], "")
        .await?
        .ok
    {
        return Err(GitError::MovedOn {
            branch: base.name().to_owned(),
        });
    }
    let (before, after) = noted(base.name());
    git(root, &["update-ref", &before, old]).await?;
    git(root, &["update-ref", &after, new]).await?;
    Ok(())
}

pub(crate) async fn commit(
    root: &Path,
    tree: &str,
    source: &Source,
    ours: &str,
    theirs: &str,
) -> Result<String, GitError> {
    let message = format!("Merge branch '{}'", source.name);
    let args = [
        "commit-tree",
        tree,
        "-p",
        ours,
        "-p",
        theirs,
        "-m",
        &message,
    ];
    Ok(git(root, &args).await?.line())
}

/// Lets git join two commits, without a folder and without moving a branch.
pub(crate) async fn join(root: &Path, ours: &str, theirs: &str) -> Result<Joined, GitError> {
    let args = [
        "merge-tree",
        "--write-tree",
        "--no-messages",
        "-z",
        ours,
        theirs,
    ];
    let output = try_git(root, &args, "").await?;
    if output.raw_parts().any(|p| std::str::from_utf8(p).is_err()) {
        // Its decision would go into a file with another name.
        return refused(
            "Both sides changed a file whose name is not plain text. Merge this one in a terminal. Nothing changed.",
        );
    }
    let mut parts = output.parts().into_iter();
    let tree = parts.next().unwrap_or_default();
    let mut open: Vec<Unjoined> = Vec::new();
    for part in parts {
        // `mode id stage`, a tab, and the path. Stage 1 is what both began with.
        let read = part.split_once('\t').and_then(|(about, path)| {
            let mut about = about.split(' ');
            let (mode, id) = (about.next()?.to_owned(), about.next()?.to_owned());
            let stage: usize = about.next()?.parse().ok()?;
            Some((path.to_owned(), stage, Version { mode, id }))
        });
        let Some((path, stage @ 1..=3, version)) = read else {
            return Err(unknown(&part));
        };
        if open.last().is_none_or(|last| last.path != path) {
            open.push(Unjoined {
                path,
                ..Unjoined::default()
            });
        }
        if let Some(last) = open.last_mut() {
            last.versions[stage - 1] = Some(version);
        }
    }
    if !output.ok && open.is_empty() {
        return Err(failed(&args, &output));
    }
    Ok(Joined { tree, open })
}

fn unknown(said: &str) -> GitError {
    GitError::Refused(format!("Git said something unknown: {said}"))
}

/// Reads what is open in every file.
pub(crate) async fn read_all(root: &Path, open: &[Unjoined]) -> Result<Vec<Conflict>, GitError> {
    let mut files = Vec::with_capacity(open.len());
    for file in open {
        files.push(read(root, file).await?);
    }
    Ok(files)
}

/// The text of a version. `None` when it is no text, too long, or no ordinary file.
async fn text_of(root: &Path, version: &Version) -> Result<Option<String>, GitError> {
    if !version.mode.starts_with("100") {
        return Ok(None);
    }
    let size = git(root, &["cat-file", "-s", &version.id]).await?.line();
    if size.parse::<u64>().map_or(true, |s| s > MOST_BYTES) {
        return Ok(None);
    }
    let output = git(root, &["cat-file", "blob", &version.id]).await?;
    let text = String::from_utf8(output.stdout).ok();
    Ok(text.filter(|t| !t.contains('\0')))
}

async fn read(root: &Path, file: &Unjoined) -> Result<Conflict, GitError> {
    let mut texts = [None, None, None];
    for (text, version) in texts.iter_mut().zip(&file.versions) {
        if let Some(version) = version {
            *text = text_of(root, version).await?;
        }
    }
    let [base, ours, theirs] = &file.versions;
    // Both have it as text: git shows the places. Without a common beginning, that is an empty file.
    if let (Some(ours), Some(theirs), [_, Some(_), Some(_)]) = (ours, theirs, &texts) {
        let is_text = base.is_none() || texts[0].is_some();
        if is_text && ours.mode == theirs.mode {
            let base = match base {
                Some(base) => base.id.clone(),
                None => git(root, &["hash-object", "-w", "--stdin"]).await?.line(),
            };
            if let Some(parts) = places(root, &ours.id, &base, &theirs.id).await? {
                return Ok(Conflict {
                    path: file.path.clone(),
                    is_whole: false,
                    parts,
                });
            }
        }
    }
    let [base, ours, theirs] = texts;
    let is_there = |n: usize| file.versions[n].is_some();
    let place = ConflictPlace {
        ours_is_there: is_there(1),
        theirs_is_there: is_there(2),
        base: base.unwrap_or_default(),
        ours: ours.unwrap_or_default(),
        theirs: theirs.unwrap_or_default(),
    };
    Ok(Conflict {
        path: file.path.clone(),
        is_whole: true,
        parts: vec![Part::Place(place)],
    })
}

/// The file in parts: what fits, and the places that do not. `None` when git finds none, so the whole file is one place.
async fn places(
    root: &Path,
    ours: &str,
    base: &str,
    theirs: &str,
) -> Result<Option<Vec<Part>>, GitError> {
    let signs = format!("--marker-size={SIGNS}");
    let args = [
        "merge-file",
        "--stdout",
        "--object-id",
        "--diff3",
        &signs,
        ours,
        base,
        theirs,
    ];
    let output = try_git(root, &args, "").await?;
    let Ok(text) = String::from_utf8(output.stdout) else {
        return Ok(None);
    };
    let parts = split(&text);
    let has_place = |parts: &Vec<Part>| parts.iter().any(|p| matches!(p, Part::Place(_)));
    Ok(parts.filter(has_place))
}

/// Cuts a file with git's signs into its parts. `None` when the signs are not in order.
fn split(text: &str) -> Option<Vec<Part>> {
    #[derive(PartialEq)]
    enum At {
        Same,
        Ours,
        Base,
        Theirs,
    }
    let is = |line: &str, sign: char| {
        let count = line.chars().take_while(|c| *c == sign).count();
        count == SIGNS
    };
    let mut parts = Vec::new();
    let (mut at, mut same, mut place) = (At::Same, String::new(), ConflictPlace::default());
    for line in text.split_inclusive('\n') {
        match at {
            At::Same if is(line, '<') => {
                if !same.is_empty() {
                    parts.push(Part::Same(std::mem::take(&mut same)));
                }
                at = At::Ours;
            }
            At::Ours if is(line, '|') => at = At::Base,
            At::Base if is(line, '=') => at = At::Theirs,
            At::Theirs if is(line, '>') => {
                place.ours_is_there = true;
                place.theirs_is_there = true;
                parts.push(Part::Place(std::mem::take(&mut place)));
                at = At::Same;
            }
            At::Same => same.push_str(line),
            At::Ours => place.ours.push_str(line),
            At::Base => place.base.push_str(line),
            At::Theirs => place.theirs.push_str(line),
        }
    }
    if !same.is_empty() {
        parts.push(Part::Same(same));
    }
    (at == At::Same).then_some(parts)
}

/// The tree of a merge with what was decided about every place. Fails when one is still open.
async fn decided(
    root: &Path,
    ours: &str,
    theirs: &str,
    decisions: &[Decision],
) -> Result<String, GitError> {
    let joined = join(root, ours, theirs).await?;
    let mut lines: Vec<u8> = Vec::new();
    for open in &joined.open {
        let file = read(root, open).await?;
        let picks: Option<Vec<&Pick>> = (0..file.places().count())
            .map(|number| {
                let mut all = decisions.iter();
                let found = all.find(|d| d.path == file.path && d.number as usize == number);
                found.map(|d| &d.pick)
            })
            .collect();
        let Some(picks) = picks else {
            return refused(format!(
                "Not every place in {} is decided. Nothing was merged.",
                file.path
            ));
        };
        let [_, ours, theirs] = &open.versions;
        // A whole file stays exactly what it is on that side, also when it is no text.
        let version = match (file.is_whole, picks.as_slice()) {
            (true, [Pick::Ours]) => ours.clone(),
            (true, [Pick::Theirs]) => theirs.clone(),
            (true, [Pick::Both]) => {
                return refused(format!(
                    "{} cannot have both sides. Choose one of them.",
                    file.path
                ))
            }
            _ => {
                let text = file.with(&picks);
                let args = ["hash-object", "-w", "--stdin"];
                let id = git_told(root, &args, text.as_bytes(), &[]).await?.line();
                let mode = ours.as_ref().or(theirs.as_ref());
                let mode = mode.map_or_else(|| "100644".to_owned(), |v| v.mode.clone());
                Some(Version { mode, id })
            }
        };
        if version.as_ref().is_some_and(|v| v.mode == REPOSITORY_MODE) {
            return refused(format!(
                "{} is a repository of its own. Merge it in a terminal.",
                file.path
            ));
        }
        // First the path goes away with all that git put there, then its new version comes.
        let nothing = "0".repeat(ours_len(open));
        lines.extend_from_slice(format!("0 {nothing}\t{}\0", file.path).as_bytes());
        if let Some(Version { mode, id }) = version {
            lines.extend_from_slice(format!("{mode} {id}\t{}\0", file.path).as_bytes());
        }
    }
    if lines.is_empty() {
        return Ok(joined.tree);
    }
    write_tree(root, &joined.tree, &lines).await
}

/// How long the names are that git gives to contents here.
fn ours_len(open: &Unjoined) -> usize {
    let first = open.versions.iter().flatten().next();
    first.map_or(40, |v| v.id.len())
}

/// A tree with some of its paths changed, made with an index that nobody else uses.
async fn write_tree(root: &Path, tree: &str, lines: &[u8]) -> Result<String, GitError> {
    let place = git(root, &["rev-parse", "--absolute-git-dir"]).await?;
    let number = INDEXES.fetch_add(1, Ordering::Relaxed);
    let own = format!("lodestone-merge-{}-{number}", std::process::id());
    let index = Path::new(&place.line()).join(own);
    let env: [(&str, &OsStr); 1] = [("GIT_INDEX_FILE", index.as_os_str())];
    let made = async {
        git_with(root, &["read-tree", tree], &env).await?;
        let args = ["update-index", "-z", "--index-info"];
        git_told(root, &args, lines, &env).await?;
        git_with(root, &["write-tree"], &env).await
    };
    let made: Result<Output, GitError> = made.await;
    if let Err(e) = std::fs::remove_file(&index) {
        tracing::warn!(error = %e, "the index of a merge was not removed");
    }
    Ok(made?.line())
}
