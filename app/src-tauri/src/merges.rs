//! Which finished plans are in the user's own branch already. Git is asked, but it never holds up a screen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lodestone_git::{Git, GitError, PlanBranch};

/// How long a screen waits for all repositories together.
const PATIENCE: Duration = Duration::from_secs(1);

/// How long a repository that did not answer in time is left alone.
const REST: Duration = Duration::from_secs(60);

/// More answers than all plans of many projects need.
const MOST: usize = 2000;

#[derive(Debug, Default)]
struct Known {
    /// Whether the first commit is in the history of the second. That never changes.
    answers: HashMap<(String, String), bool>,
    /// The repositories that did not answer in time, and when they were asked.
    slow: HashMap<PathBuf, Instant>,
}

/// What git said about finished plans.
#[derive(Debug, Default)]
pub struct Merges(Arc<Mutex<Known>>);

fn lock(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Merges {
    /// For each repository with its plans, those whose commits are there and not in the branch that is checked out.
    /// `None` when git does not say it, or not soon.
    pub async fn waiting(
        &self,
        asked: Vec<(PathBuf, Vec<PlanBranch>)>,
    ) -> Vec<Option<Vec<PlanBranch>>> {
        let until = tokio::time::Instant::now() + PATIENCE;
        // Each on its own, also on another thread: a folder on a lost network drive holds up whoever touches it.
        let looks: Vec<_> = asked
            .into_iter()
            .map(|(root, plans)| {
                let rests = |at: &Instant| at.elapsed() < REST;
                if lock(&self.0).slow.get(&root).is_some_and(rests) {
                    return (root, None);
                }
                let (known, place) = (self.0.clone(), root.clone());
                let look = async move { look(&known, &place, plans).await.ok() };
                (root, Some(tokio::spawn(look)))
            })
            .collect();
        let mut found = Vec::with_capacity(looks.len());
        for (root, look) in looks {
            let Some(look) = look else {
                found.push(None);
                continue;
            };
            let answer = tokio::time::timeout_at(until, look).await;
            let mut known = lock(&self.0);
            if answer.is_err() {
                known.slow.insert(root, Instant::now());
            } else {
                known.slow.remove(&root);
            }
            found.push(answer.ok().and_then(Result::ok).flatten());
        }
        found
    }
}

/// The plans whose branch is there and not in the history of what is checked out.
async fn look(
    known: &Mutex<Known>,
    root: &Path,
    plans: Vec<PlanBranch>,
) -> Result<Vec<PlanBranch>, GitError> {
    let (head, tips) = Git.tips(root, &plans).await?;
    let mut waiting = Vec::new();
    for plan in plans {
        // Without its branch, there is nothing left to merge.
        let Some(tip) = tips.get(plan.name()) else {
            continue;
        };
        let pair = (tip.clone(), head.clone());
        let before = lock(known).answers.get(&pair).copied();
        let is_merged = match before {
            Some(answer) => answer,
            None => Git.is_in(root, tip, &head).await?,
        };
        let mut known = lock(known);
        if known.answers.len() >= MOST {
            known.answers.clear();
        }
        known.answers.insert(pair, is_merged);
        if !is_merged {
            waiting.push(plan);
        }
    }
    Ok(waiting)
}
