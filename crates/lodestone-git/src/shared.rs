//! Files of the branches that the people of a project share, without checking them out.

use std::collections::HashSet;
use std::path::Path;

use crate::command::{failed, look, try_git_here, GitError};
use crate::Git;

/// Branches on which work comes together. The branch of one person can hold anything, and is not read.
const SHARED: [&str; 11] = [
    "main",
    "master",
    "trunk",
    "develop",
    "development",
    "dev",
    "staging",
    "stage",
    "integration",
    "next",
    // The one that a remote calls its main one.
    "HEAD",
];

/// Most branches that are read of one project, the newest first.
const MAX_BRANCHES: usize = 4;

/// Most files that are read of one project, and the largest one, in bytes.
const MAX_FILES: usize = 500;
const MAX_SIZE: usize = 1_000_000;

/// A file as a branch has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFile {
    /// The branch, such as `origin/develop`.
    pub branch: String,
    /// The path from the folder of the project.
    pub path: String,
    /// What it says there.
    pub text: String,
}

impl Git {
    /// The files that `is_wanted` chooses by their path, on the shared branches with work that is not in the folder. It only reads what is
    /// on this computer, and starts nothing that the repository names.
    pub async fn files_of_shared_branches(
        &self,
        root: &Path,
        is_wanted: impl Fn(&str) -> bool,
    ) -> Result<Vec<SharedFile>, GitError> {
        let mut found = vec![];
        let mut seen = HashSet::new();
        for (branch, commit) in shared_branches(root).await? {
            for (path, blob) in files_of(root, &commit).await? {
                if found.len() < MAX_FILES
                    && is_wanted(&path)
                    && seen.insert((path.clone(), blob.clone()))
                {
                    found.push((branch.clone(), path, blob));
                }
            }
        }
        let ids: Vec<&str> = found.iter().map(|(_, _, blob)| blob.as_str()).collect();
        let texts = texts_of(root, &ids).await?;
        let files = found.into_iter().zip(texts);
        let files = files.filter_map(|((branch, path, _), text)| {
            Some(SharedFile {
                branch,
                path,
                text: text?,
            })
        });
        Ok(files.collect())
    }

    /// The files that `is_wanted` chooses by their path, as a commit or a branch has them. Nothing is checked out.
    pub async fn files_at(
        &self,
        root: &Path,
        commit: &str,
        is_wanted: impl Fn(&str) -> bool,
    ) -> Result<Vec<SharedFile>, GitError> {
        let mut files = files_of(root, commit).await?;
        files.retain(|(path, _)| is_wanted(path));
        files.truncate(MAX_FILES);
        let ids: Vec<&str> = files.iter().map(|(_, blob)| blob.as_str()).collect();
        let texts = texts_of(root, &ids).await?;
        let files = files.into_iter().zip(texts);
        let files = files.filter_map(|((path, _), text)| {
            Some(SharedFile {
                branch: commit.to_owned(),
                path,
                text: text?,
            })
        });
        Ok(files.collect())
    }
}

/// The shared branches that have a commit which the folder has not, each with its last commit.
async fn shared_branches(root: &Path) -> Result<Vec<(String, String)>, GitError> {
    let args = [
        "for-each-ref",
        "--no-merged=HEAD",
        "--sort=-committerdate",
        "--format=%(objectname) %(refname)",
        "refs/heads/",
        "refs/remotes/",
    ];
    let said = look(root, &args).await?;
    if !said.ok {
        return Err(failed(&args, &said));
    }
    let mut branches: Vec<(String, String)> = vec![];
    for line in said.text().lines() {
        let Some((commit, name)) = line.split_once(' ') else {
            continue;
        };
        let own = name.strip_prefix("refs/heads/");
        let there = name.strip_prefix("refs/remotes/");
        let short = own.or_else(|| Some(there?.split_once('/')?.1));
        let is_shared = short.is_some_and(|short| SHARED.contains(&short));
        // The same commit has one name here and one at the remote.
        let is_new = !branches.iter().any(|(_, known)| known == commit);
        if let (Some(name), true, true) = (own.or(there), is_shared, is_new) {
            branches.push((name.to_owned(), commit.to_owned()));
        }
    }
    branches.truncate(MAX_BRANCHES);
    Ok(branches)
}

/// Every ordinary file of a commit that is not too large: its path and the name of its content.
async fn files_of(root: &Path, commit: &str) -> Result<Vec<(String, String)>, GitError> {
    let args = ["ls-tree", "-r", "-l", "-z", "--full-tree", commit];
    let said = try_git_here(root, &args, "").await?;
    if !said.ok {
        return Err(failed(&args, &said));
    }
    let parts = said.parts();
    let files = parts.iter().filter_map(|line| {
        let (about, path) = line.split_once('\t')?;
        let [mode, "blob", blob, size] = about.split_whitespace().collect::<Vec<_>>()[..] else {
            return None;
        };
        // A link holds only a path.
        let is_file = mode.starts_with("100") && size.parse::<usize>().ok()? <= MAX_SIZE;
        is_file.then(|| (path.to_owned(), blob.to_owned()))
    });
    Ok(files.collect())
}

/// The contents with these names, in their order. `None` for one that is no text, or not on this computer.
async fn texts_of(root: &Path, blobs: &[&str]) -> Result<Vec<Option<String>>, GitError> {
    if blobs.is_empty() {
        return Ok(vec![]);
    }
    let args = ["cat-file", "--batch"];
    let input = format!("{}\n", blobs.join("\n"));
    let said = try_git_here(root, &args, &input).await?;
    if !said.ok {
        return Err(failed(&args, &said));
    }
    let mut rest = &said.stdout[..];
    let mut texts = vec![];
    for _ in blobs {
        let Some(end) = rest.iter().position(|b| *b == b'\n') else {
            break;
        };
        let head = String::from_utf8_lossy(&rest[..end]);
        rest = &rest[end + 1..];
        // `<name> blob <size>`, or `<name> missing`.
        let size = head
            .split(' ')
            .nth(2)
            .and_then(|size| size.parse::<usize>().ok());
        let content = size.and_then(|size| rest.get(..size));
        texts.push(content.and_then(|c| String::from_utf8(c.to_vec()).ok()));
        if let Some(content) = content {
            rest = rest.get(content.len() + 1..).unwrap_or_default();
        }
    }
    Ok(texts)
}
