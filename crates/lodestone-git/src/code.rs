//! The code in the user's own folder, one file at a time: which files there are, taking one changed part back, and keeping
//! what was there before the window wrote over it.

use std::path::Path;

use crate::command::{failed, git, git_told, git_with, look, run_for_user, GitError};
use crate::repo::{add, commit_at, require_own_repository, PATCH};
use crate::snapshot::Look;
use crate::{Git, Worktree};

/// Where a text keeps a name that the window wrote over. No remote gets it.
const KEPT: &str = "refs/lodestone/left/files";

/// Some lines that were changed together, by where they were and where they are. A start without lines is the line before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    /// The first line that was there before.
    pub old_from: u32,
    /// How many there were.
    pub old_lines: u32,
    /// The first line that is there now.
    pub new_from: u32,
    /// How many there are.
    pub new_lines: u32,
}

/// Reads `@@ -12,3 +12,4 @@`. Git leaves out a count of one.
fn part_of(line: &str) -> Option<Part> {
    let mut words = line.strip_prefix("@@ ")?.split(' ');
    let mut read = |sign: char| {
        let word = words.next()?.strip_prefix(sign)?;
        let (from, count) = word.split_once(',').unwrap_or((word, "1"));
        Some((from.parse().ok()?, count.parse().ok()?))
    };
    let (old_from, old_lines) = read('-')?;
    let (new_from, new_lines) = read('+')?;
    Some(Part {
        old_from,
        old_lines,
        new_from,
        new_lines,
    })
}

/// The first line of a part that is taken out alone. Git looks for the place by the number of the *other* side, and that one is
/// only true together with the parts before it. So the other side gets the number that it has without them.
fn alone(part: Part) -> String {
    let Part {
        old_lines,
        new_from,
        new_lines,
        ..
    } = part;
    let first = if new_lines > 0 {
        new_from
    } else {
        new_from + 1
    };
    let old_from = if old_lines > 0 { first } else { first - 1 };
    format!("@@ -{old_from},{old_lines} +{new_from},{new_lines} @@\n")
}

/// The patch with only this part, or `None` when it has no such part. `patch` is of one file, without lines around the parts.
fn only(patch: &[u8], part: Part) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = patch.split_inclusive(|b| *b == b'\n').collect();
    let starts: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].starts_with(b"@@ "))
        .collect();
    let at = starts
        .iter()
        .position(|i| part_of(&String::from_utf8_lossy(lines[*i])) == Some(part))?;
    let end = starts.get(at + 1).copied().unwrap_or(lines.len());
    let head = &lines[..starts[0]];
    let body = lines[starts[at] + 1..end].concat();
    Some([head.concat(), alone(part).into_bytes(), body].concat())
}

impl Git {
    /// Every file of the user's folder that git does not ignore, by path. What is deleted there is left out.
    pub async fn all_files(&self, root: &Path) -> Result<Vec<String>, GitError> {
        require_own_repository(root).await?;
        let args = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ];
        let mut all = git(root, &args).await?.parts();
        let gone = git(root, &["ls-files", "-z", "--deleted"]).await?.parts();
        let gone: std::collections::HashSet<String> = gone.into_iter().collect();
        // A repository inside the project is named as a folder.
        all.retain(|p| !p.ends_with('/') && !gone.contains(p));
        all.sort();
        all.dedup();
        Ok(all)
    }

    /// Keeps a text of the user's folder in the repository, and gives the name to get it back by.
    pub async fn keep_text(&self, root: &Path, text: &str) -> Result<String, GitError> {
        require_own_repository(root).await?;
        let args = ["hash-object", "-w", "--stdin"];
        let name = git_told(root, &args, text.as_bytes(), &[]).await?.line();
        git(root, &["update-ref", &format!("{KEPT}/{name}"), &name]).await?;
        Ok(name)
    }

    /// A text that [`Git::keep_text`] kept. `None` when nothing is kept under this name.
    pub async fn kept_text(&self, root: &Path, name: &str) -> Result<Option<String>, GitError> {
        let is_name = name.len() >= 40 && name.bytes().all(|b| b.is_ascii_hexdigit());
        if !is_name {
            return Ok(None);
        }
        let args = ["cat-file", "blob", &format!("{KEPT}/{name}")];
        let said = look(root, &args).await?;
        Ok(said.ok.then(|| said.text()))
    }

    /// Takes one changed part of a file back, so that these lines are as they were committed. The others stay. `stamp` is of
    /// the look at the folder that showed the part, see [`crate::FolderLook`].
    pub async fn take_part_out(
        &self,
        root: &Path,
        path: &str,
        part: Part,
        stamp: &str,
    ) -> Result<(), GitError> {
        let moved = || {
            GitError::Refused(format!(
                "{path} changed since you looked at it. Look at it again. Nothing was taken out."
            ))
        };
        require_own_repository(root).await?;
        let base = commit_at(root, "HEAD").await?.ok_or(GitError::NoCommit)?;
        let tree = Worktree {
            path: root.to_owned(),
            base,
        };
        let look = Look::at(&tree).await?;
        add(root, &look.env()).await?;
        let now = look.tree(&tree).await?;
        let args = ["diff-tree", "-r", "-z", "--name-only", stamp, &now];
        if git(root, &args).await?.parts().iter().any(|p| p == path) {
            return Err(moved());
        }
        let literal = format!(":(literal){path}");
        let mut args = vec!["diff", "--cached", "--unified=0", "--binary"];
        args.extend(PATCH);
        args.extend([tree.base.as_str(), "--", &literal]);
        let patch = git_with(root, &args, &look.env()).await?.stdout;
        let patch = only(&patch, part).ok_or_else(moved)?;
        // Without lines around it a part fits only by its number: see `alone`. The check above says that the numbers are still true.
        let args = [
            "apply",
            "--reverse",
            "--unidiff-zero",
            "--whitespace=nowarn",
            "-",
        ];
        let done = run_for_user(root, &args, &patch).await?;
        match done.ok {
            true => Ok(()),
            false => Err(failed(&args, &done)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_part_is_found_by_its_lines() {
        let patch = b"diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1,2 @@\n-one\n+1\n+2\n@@ -9,0 +11 @@ fn x()\n+new\n";
        let part = |old_from, old_lines, new_from, new_lines| Part {
            old_from,
            old_lines,
            new_from,
            new_lines,
        };
        let found = only(patch, part(9, 0, 11, 1)).expect("it is there");
        let found = String::from_utf8(found).expect("it is text");
        assert!(found.starts_with("diff --git"), "{found}");
        assert!(
            found.ends_with("+++ b/a\n@@ -10,0 +11,1 @@\n+new\n"),
            "{found}"
        );
        assert!(only(patch, part(1, 1, 1, 2)).is_some());
        assert!(only(patch, part(1, 1, 1, 1)).is_none());
    }
}
