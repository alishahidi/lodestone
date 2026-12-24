//! Finished plans whose commits are not in the user's own branch yet.

use std::collections::HashMap;
use std::path::PathBuf;

use lodestone_domain::{Id, Project, Timestamp};
use lodestone_git::PlanBranch;
use lodestone_store::OverPlan;
use serde::Serialize;

use crate::error::AppResult;
use crate::state::AppState;

/// A plan whose tasks are all over, and whose commits the user has not merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct FinishedPlan {
    /// The project.
    pub project_id: Id,
    /// Its name.
    pub project: String,
    /// The branch with the commits.
    pub branch: String,
    /// When the last of its tasks was over.
    pub since: Timestamp,
    /// Whether git was seen saying that it is not merged. If not, it may be.
    pub is_seen: bool,
}

/// The finished plans of a workspace that wait to be merged, the one that waits longest first.
pub(super) async fn finished_plans(
    state: &AppState,
    workspace_id: &str,
    projects: &[Project],
) -> AppResult<Vec<FinishedPlan>> {
    let over = state.store.over_plans(workspace_id).await?;
    let mut asked: Vec<(&Project, Vec<PlanBranch>)> = Vec::new();
    for OverPlan {
        project_id, branch, ..
    } in &over
    {
        let Some(branch) = PlanBranch::new(branch) else {
            continue;
        };
        match asked.iter_mut().find(|(p, _)| p.id == *project_id) {
            Some((_, plans)) => plans.push(branch),
            // A project that was added in this moment is there the next time.
            None => asked.extend(
                projects
                    .iter()
                    .find(|p| p.id == *project_id)
                    .map(|p| (p, vec![branch])),
            ),
        }
    }
    let question = asked
        .iter()
        .map(|(p, plans)| (PathBuf::from(&p.root_path), plans.clone()))
        .collect();
    let answers = state.merges.waiting(question).await;
    let by_project: HashMap<&str, _> = asked
        .iter()
        .zip(answers)
        .map(|((p, _), answer)| (p.id.as_str(), (p, answer)))
        .collect();
    let waits = |plan: OverPlan| {
        let (project, answer) = by_project.get(plan.project_id.as_str())?;
        let is_waiting = |all: &Vec<PlanBranch>| all.iter().any(|b| b.name() == plan.branch);
        let is_seen = answer.as_ref().is_some_and(is_waiting);
        (is_seen || answer.is_none()).then(|| FinishedPlan {
            project_id: plan.project_id,
            project: project.name.clone(),
            branch: plan.branch,
            since: plan.since,
            is_seen,
        })
    };
    Ok(over.into_iter().filter_map(waits).collect())
}
