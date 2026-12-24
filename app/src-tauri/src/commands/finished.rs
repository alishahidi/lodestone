//! Finished plans whose commits are not in the user's own branch yet.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lodestone_domain::{Finish, Id, Project, ProjectBranch, PullState, Timestamp};
use lodestone_git::{Git, PlanBranch};
use lodestone_store::OverPlan;
use serde::Serialize;

use crate::error::AppResult;
use crate::merges::Going;
use crate::state::AppState;

/// How long a project may take to say its branches. The user waits for the screen.
const PATIENCE: Duration = Duration::from_secs(1);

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
    /// Its only task, when it is a request of its own without a plan.
    pub request_id: Option<Id>,
    /// The branch that it goes to, when that is known.
    pub base: Option<String>,
    /// What the user wants with it.
    pub finish: Finish,
}

/// The finished plans of a workspace that wait to be merged, the one that waits longest first.
pub(super) async fn finished_plans(
    state: &AppState,
    workspace_id: &str,
    projects: &[Project],
) -> AppResult<Vec<FinishedPlan>> {
    let over = state.store.over_plans(workspace_id).await?;
    let mut known: HashMap<Id, Vec<ProjectBranch>> = HashMap::new();
    for project in projects {
        let branches = state.store.known_branches(&project.id).await?;
        known.insert(project.id.clone(), branches);
    }
    let known_of = |project_id: &str, branch: &str| {
        let mut all = known.get(project_id)?.iter();
        all.find(|b| b.name == branch)
    };
    // One that the user wants to keep, and one that others look at now, does not wait for the user.
    let is_settled = |b: &ProjectBranch| {
        b.finish == Finish::Keep || matches!(b.pr_state, Some(PullState::Open | PullState::Merged))
    };
    let mut asked: Vec<(&Project, Vec<Going>)> = Vec::new();
    for OverPlan {
        project_id, branch, ..
    } in &over
    {
        let about = known_of(project_id, branch);
        if about.is_some_and(is_settled) {
            continue;
        }
        let Some(name) = PlanBranch::new(branch) else {
            continue;
        };
        let branch = (name, about.and_then(|b| PlanBranch::new(&b.base)));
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
        let about = known_of(&plan.project_id, &plan.branch);
        if about.is_some_and(is_settled) {
            return None;
        }
        let (project, answer) = by_project.get(plan.project_id.as_str())?;
        let is_waiting = |all: &Vec<PlanBranch>| all.iter().any(|b| b.name() == plan.branch);
        let is_seen = answer.as_ref().is_some_and(is_waiting);
        (is_seen || answer.is_none()).then(|| FinishedPlan {
            base: about.map(|b| b.base.clone()),
            finish: about.map_or(project.settings.branches.finish, |b| b.finish),
            project_id: plan.project_id,
            project: project.name.clone(),
            branch: plan.branch,
            since: plan.since,
            is_seen,
            request_id: plan.request_id,
        })
    };
    let mut finished: Vec<FinishedPlan> = over.into_iter().filter_map(waits).collect();
    // One from before Lodestone noted where a branch goes.
    // A repository that did not answer above is not asked again.
    let unknown = |p: &&mut FinishedPlan| p.base.is_none() && p.is_seen;
    for plan in finished.iter_mut().filter(unknown) {
        let Some(project) = projects.iter().find(|p| p.id == plan.project_id) else {
            continue;
        };
        let asked = Git.branches(Path::new(&project.root_path));
        if let Ok(Ok(all)) = tokio::time::timeout(PATIENCE, asked).await {
            let base = super::branches::usual_base(project, &all).ok();
            plan.base = base.filter(|b| *b != plan.branch);
        }
    }
    Ok(finished)
}
