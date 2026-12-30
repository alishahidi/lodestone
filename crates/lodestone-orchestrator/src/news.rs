//! What the user wants to hear about while they do something else: a task needs them, a plan is finished, or work
//! stopped by itself. What they did themselves is no news.

use std::collections::HashSet;

use lodestone_domain::walk::{StepKind, Walk};
use lodestone_domain::{Id, ProjectStatus};
use lodestone_store::{EndedProject, Store, StoreError, WaitingTask};

use crate::schedule::{only_waits_for_you, CLOSED, ONLY_CHOSEN};
use crate::steer::{is_cancelled, ALL_PAUSED};

/// Something that the user may want to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    /// The same thing has the same id, also after a restart. When it happens again, it has another one.
    pub id: String,
    /// Its workspace.
    pub workspace_id: Id,
    /// What it is.
    pub what: Happened,
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Happened {
    /// A task goes on only when the user decides, or its session asks something.
    NeedsYou {
        /// Its project.
        project_id: Id,
        /// The task.
        task_id: Id,
        /// Its key, such as `BIL-5`.
        key: String,
    },
    /// A request goes on only when the user looks at it.
    RequestNeedsYou {
        /// Its project.
        project_id: Id,
        /// The request.
        walk_id: Id,
    },
    /// Every task of a project is over.
    Finished {
        /// The project.
        project_id: Id,
    },
    /// Every task of a request for several projects is over.
    ChangeFinished {
        /// The change set.
        change_id: Id,
    },
    /// The work on a project stopped by itself.
    Stopped {
        /// The project.
        project_id: Id,
    },
}

/// Everything of that kind that is so now, in all workspaces.
pub async fn news(store: &Store) -> Result<Vec<News>, StoreError> {
    let asks = store.open_permissions().await?.into_iter().map(|q| News {
        id: format!("ask {}", q.id),
        workspace_id: q.workspace_id,
        what: Happened::NeedsYou {
            project_id: q.project_id,
            task_id: q.task_id,
            key: q.task_key,
        },
    });
    let waiting = store.waiting_tasks().await?.into_iter();
    let mut all: Vec<News> = asks.chain(waiting.filter_map(of_task)).collect();
    for project in store.ended_projects().await? {
        all.extend(of_project(store, project).await?);
    }
    let requests = store.waiting_walks().await?.into_iter();
    all.extend(requests.filter_map(|(workspace, walk)| of_request(workspace, &walk)));
    // The projects of one change set end together.
    let mut seen = HashSet::new();
    all.retain(|n| seen.insert(n.id.clone()));
    Ok(all)
}

fn of_task(task: WaitingTask) -> Option<News> {
    if task.reason.as_deref().is_some_and(is_cancelled) {
        return None;
    }
    Some(News {
        id: format!("task {} {}", task.id, task.since),
        workspace_id: task.workspace_id,
        what: Happened::NeedsYou {
            project_id: task.project_id,
            task_id: task.id,
            key: task.key,
        },
    })
}

/// A step that waits for a task or for a plan is told by those.
fn of_request(workspace_id: Id, walk: &Walk) -> Option<News> {
    let step = &walk.steps[walk.current()?];
    if step.task_id.is_some() || step.kind == StepKind::Plan {
        return None;
    }
    Some(News {
        id: format!("request {} {}", walk.id, step.kind),
        workspace_id,
        what: Happened::RequestNeedsYou {
            project_id: walk.project_id.clone(),
            walk_id: walk.id.clone(),
        },
    })
}

async fn of_project(store: &Store, project: EndedProject) -> Result<Option<News>, StoreError> {
    let reason = project.reason.as_deref();
    let is_finished = project.status == ProjectStatus::Completed || reason == Some(ONLY_CHOSEN);
    if !is_finished && !reason.is_some_and(stopped_by_itself) {
        return Ok(None);
    }
    let change = project.change_id.as_ref().filter(|_| is_finished);
    if let Some(change_id) = change {
        let change = store.get_change_set(change_id).await?;
        let mut tasks = change.parts.iter().filter_map(|p| p.task.as_ref());
        // The other projects still work on it.
        if !tasks.all(|t| t.status.is_terminal()) {
            return Ok(None);
        }
        return Ok(Some(News {
            id: format!("change {change_id}"),
            workspace_id: change.workspace_id,
            what: Happened::ChangeFinished {
                change_id: change_id.clone(),
            },
        }));
    }
    let project_id = project.id;
    Ok(Some(News {
        id: format!("project {project_id} {}", project.since),
        workspace_id: project.workspace_id,
        what: match is_finished {
            true => Happened::Finished { project_id },
            false => Happened::Stopped { project_id },
        },
    }))
}

/// Whether a project paused for a reason that is neither the user's own nor one that its tasks tell already.
fn stopped_by_itself(reason: &str) -> bool {
    reason != CLOSED && reason != ALL_PAUSED && !only_waits_for_you(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nobody_chose_is_a_stop() {
        for own in [
            CLOSED,
            ALL_PAUSED,
            "BIL-5 needs you.",
            "BIL-5, BIL-6 and BIL-12 need you.",
            "BIL-5 needs you. BIL-6 is paused.",
            "A2-5 and A2-7 are paused.",
        ] {
            assert!(!stopped_by_itself(own), "{own}");
        }
        for stop in [
            "80% of today's budget is used, 80k of 100k tokens. Raise the limit, or go on tomorrow.",
            "Claude Code 2.1.1 did not ask the guard.",
            "The tasks that are left wait for each other.",
            "Sign-in needs you.",
            "UTF-8 is not known here.",
        ] {
            assert!(stopped_by_itself(stop), "{stop}");
        }
    }
}
