//! What Live says about tasks whose work ended: how, when, and what comes next.

use std::collections::HashMap;

use lodestone_domain::readiness::next_tasks;
use lodestone_domain::{Id, Milestone, Project, ProjectStatus, Task, Timestamp};
use serde::Serialize;

use super::task::{with_runs, WorkItem};
use crate::error::AppResult;
use crate::state::AppState;

/// Most tasks in [`ended_lately`].
const MOST_ENDED: i64 = 12;

/// A task whose work ended, in whatever way.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct EndedTask {
    /// The task as it is now.
    pub item: WorkItem,
    /// When its work ended. A later decision of the user does not change this.
    pub ended_at: Timestamp,
    /// What comes next in its project. `None` when nothing goes on by itself.
    pub next: Option<WhatNext>,
}

/// What comes after a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WhatNext {
    /// Another task of the project.
    Task {
        /// Its id.
        id: Id,
        /// Its key.
        key: String,
        /// Whether it is worked on already. If not, it starts next.
        runs: bool,
    },
    /// Nothing is left to do in its plan.
    PlanFinished,
    /// It goes on only when the user decides.
    NeedsYou,
}

/// What decides about the next task of a project.
struct Around {
    /// Whether the project is worked on, so that other tasks start by themselves.
    goes_on: bool,
    places: usize,
    tasks: Vec<Task>,
    milestones: Vec<Milestone>,
    chosen: Vec<Id>,
}

impl Around {
    async fn read(state: &AppState, project: &Project) -> AppResult<Self> {
        let store = &state.store;
        Ok(Self {
            goes_on: project.status == ProjectStatus::Running,
            places: usize::from(project.settings.effective_concurrency()),
            tasks: store.list_tasks_to_start(&project.id).await?,
            milestones: store.list_milestones(&project.id).await?,
            chosen: store.chosen_tasks(&project.id).await?,
        })
    }

    /// The branch of a task's plan. All tasks without a plan share one.
    fn plan_of(&self, task: &Task) -> Option<&str> {
        let own = |m: &&Milestone| task.milestone_id.as_ref() == Some(&m.id);
        self.milestones.iter().find(own).map(|m| m.branch.as_str())
    }

    fn after(&self, task: &Task) -> Option<WhatNext> {
        if !task.status.is_terminal() {
            return Some(WhatNext::NeedsYou);
        }
        let plan = self.plan_of(task);
        let mut own = self.tasks.iter().filter(|t| self.plan_of(t) == plan);
        if own.all(|t| t.status.is_terminal()) {
            return Some(WhatNext::PlanFinished);
        }
        let named = |t: &Task, runs| WhatNext::Task {
            id: t.id.clone(),
            key: t.key.clone(),
            runs,
        };
        if let Some(runs) = self.tasks.iter().find(|t| t.status.is_active()) {
            return Some(named(runs, true));
        }
        let next = next_tasks(
            &self.tasks,
            &self.milestones,
            &[],
            self.places,
            &self.chosen,
        );
        next.first()
            .filter(|_| self.goes_on)
            .map(|t| named(t, false))
    }
}

/// The tasks of a workspace whose work ended last, the newest first. `projects` are those of the workspace.
pub(super) async fn ended_lately(
    state: &AppState,
    workspace_id: &str,
    projects: &[Project],
) -> AppResult<Vec<EndedTask>> {
    let ended = state
        .store
        .list_tasks_ended(workspace_id, MOST_ENDED)
        .await?;
    let mut around: HashMap<&str, Around> = HashMap::new();
    let mut tasks = Vec::with_capacity(ended.len());
    let mut rest = Vec::with_capacity(ended.len());
    for (task, ended_at) in ended {
        // A project that was added in this moment is there the next time.
        let Some(project) = projects.iter().find(|p| p.id == task.project_id) else {
            continue;
        };
        if !around.contains_key(project.id.as_str()) {
            around.insert(&project.id, Around::read(state, project).await?);
        }
        let next = around.get(project.id.as_str()).and_then(|a| a.after(&task));
        tasks.push((project.name.clone(), task));
        rest.push((ended_at, next));
    }
    let items = with_runs(state, tasks).await?;
    let whole = |(item, (ended_at, next))| EndedTask {
        item,
        ended_at,
        next,
    };
    Ok(items.into_iter().zip(rest).map(whole).collect())
}
