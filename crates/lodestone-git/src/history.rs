//! The commits of every branch, to draw how they go together.

use std::collections::HashMap;
use std::path::Path;

use crate::command::{git, GitError};
use crate::repo::{commit_at, require_own_repository};
use crate::Git;

/// One commit among those of every branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryCommit {
    /// Its name.
    pub id: String,
    /// The commits it was made on: two for a merge.
    pub parents: Vec<String>,
    /// Who made it.
    pub author: String,
    /// When, in milliseconds.
    pub made_at: i64,
    /// The first line of its message.
    pub subject: String,
    /// The branches that end here. One of a remote has the name of the remote before it.
    pub branches: Vec<String>,
}

impl Git {
    /// The newest commits of the branches here and on the remotes, each before those it was made on.
    pub async fn history(&self, root: &Path, most: u32) -> Result<Vec<HistoryCommit>, GitError> {
        require_own_repository(root).await?;
        if commit_at(root, "HEAD").await?.is_none() {
            return Ok(Vec::new());
        }
        let args = [
            "for-each-ref",
            "--format=%(objectname) %(refname:lstrip=2)",
            "refs/heads",
            "refs/remotes",
        ];
        let mut ends: HashMap<String, Vec<String>> = HashMap::new();
        for line in git(root, &args).await?.text().lines() {
            if let Some((commit, name)) = line.split_once(' ') {
                if !name.ends_with("/HEAD") {
                    ends.entry(commit.to_owned())
                        .or_default()
                        .push(name.to_owned());
                }
            }
        }
        let most = format!("--max-count={most}");
        let args = [
            "log",
            "-z",
            "--date-order",
            &most,
            "--format=%H%x1f%P%x1f%an%x1f%ct%x1f%s",
            "HEAD",
            "--branches",
            "--remotes",
            "--",
        ];
        let read = |line: &String| {
            let mut parts = line.splitn(5, '\u{1f}');
            let id = parts.next()?.to_owned();
            Some(HistoryCommit {
                parents: parts
                    .next()?
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
                author: parts.next()?.to_owned(),
                made_at: parts.next()?.parse::<i64>().ok()? * 1000,
                subject: parts.next()?.to_owned(),
                branches: ends.get(&id).cloned().unwrap_or_default(),
                id,
            })
        };
        Ok(git(root, &args)
            .await?
            .parts()
            .iter()
            .filter_map(read)
            .collect())
    }
}
