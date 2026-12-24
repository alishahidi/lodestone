//! State machines for tasks and projects.
//!
//! Every status change goes through [`TaskStatus::transition`] or
//! [`ProjectStatus::transition`], so an invalid move is an error, not a
//! silent corruption.

use crate::enums::{ProjectStatus, TaskStatus};

/// A status change that the state machine does not allow.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cannot move {entity} from {from} to {to}")]
pub struct TransitionError {
    /// `task` or `project`.
    pub entity: &'static str,
    /// Current status.
    pub from: String,
    /// Requested status.
    pub to: String,
}

impl TaskStatus {
    /// Statuses reachable from `self`.
    pub fn next_statuses(self) -> &'static [TaskStatus] {
        use TaskStatus::*;
        match self {
            Todo => &[Ready, Blocked, Skipped, Done],
            Ready => &[InProgress, Todo, Blocked, Skipped, Done, WithYou],
            // Back to Ready: cancelled, interrupted or stopped by a budget.
            InProgress => &[Verifying, Failed, NeedsHuman, Ready, Paused],
            Paused => &[Ready, NeedsHuman, Skipped, Done, WithYou],
            // Only the user ends it: see `TaskStatus::give_back`.
            WithYou => &[],
            Verifying => &[Done, Failed, NeedsHuman, Ready],
            // Paused: its files went back to a checkpoint, and it can go on from there.
            Failed => &[Ready, NeedsHuman, Skipped, Todo, Done, Paused, WithYou],
            Blocked => &[Todo, Ready, Skipped],
            NeedsHuman => &[Ready, Todo, Skipped, Done, Paused, WithYou],
            Skipped => &[Todo],
            // Revert of the task commit.
            Done => &[Todo],
        }
    }

    /// Whether moving from `self` to `to` is allowed. Staying put is allowed.
    pub fn can_transition_to(self, to: TaskStatus) -> bool {
        self == to || self.next_statuses().contains(&to)
    }

    /// Returns `to` if the move is allowed.
    pub fn transition(self, to: TaskStatus) -> Result<TaskStatus, TransitionError> {
        if self.can_transition_to(to) {
            Ok(to)
        } else {
            Err(TransitionError {
                entity: "task",
                from: self.to_string(),
                to: to.to_string(),
            })
        }
    }

    /// The status after the commit of a finished task was taken off its branch. Only the review of a change set does that:
    /// for everybody else a finished task cannot be skipped.
    pub fn roll_back(self) -> Result<TaskStatus, TransitionError> {
        self.only_from(TaskStatus::Done, TaskStatus::Skipped)
    }

    /// The status after that commit was put back.
    pub fn bring_back(self) -> Result<TaskStatus, TransitionError> {
        self.only_from(TaskStatus::Skipped, TaskStatus::Done)
    }

    /// The status after the user gave a task back that they worked on by hand. Nobody else ends that.
    pub fn give_back(self) -> Result<TaskStatus, TransitionError> {
        self.only_from(TaskStatus::WithYou, TaskStatus::Ready)
    }

    fn only_from(self, from: TaskStatus, to: TaskStatus) -> Result<TaskStatus, TransitionError> {
        if self == from {
            return Ok(to);
        }
        Err(TransitionError {
            entity: "task",
            from: self.to_string(),
            to: to.to_string(),
        })
    }

    /// True when no more work will happen without a person (`done`, `skipped`).
    pub fn is_terminal(self) -> bool {
        matches!(self, TaskStatus::Done | TaskStatus::Skipped)
    }

    /// True when a run is attached (`in_progress`, `verifying`).
    pub fn is_active(self) -> bool {
        matches!(self, TaskStatus::InProgress | TaskStatus::Verifying)
    }

    /// True when dependents may start: `done`, or `skipped` by the user.
    pub fn satisfies_dependency(self) -> bool {
        self.is_terminal()
    }

    /// True while the task's fields may be edited from the UI.
    pub fn is_editable(self) -> bool {
        matches!(
            self,
            TaskStatus::Todo
                | TaskStatus::Ready
                | TaskStatus::Blocked
                | TaskStatus::Failed
                | TaskStatus::NeedsHuman
        )
    }
}

impl ProjectStatus {
    /// Statuses reachable from `self`.
    pub fn next_statuses(self) -> &'static [ProjectStatus] {
        use ProjectStatus::*;
        match self {
            // Draft → Running covers a small job that skips planning.
            Draft => &[Planning, Running, Archived],
            Planning => &[AwaitingApproval, Draft, Running],
            AwaitingApproval => &[Running, Planning, Draft, Archived],
            Running => &[Paused, Completed, Planning],
            Paused => &[Running, Planning, Completed, Archived],
            // Back to a draft when the next plan is approved.
            Completed => &[Planning, Draft, Running, Archived],
            Archived => &[Draft],
        }
    }

    /// Whether moving from `self` to `to` is allowed. Staying put is allowed.
    pub fn can_transition_to(self, to: ProjectStatus) -> bool {
        self == to || self.next_statuses().contains(&to)
    }

    /// Returns `to` if the move is allowed.
    pub fn transition(self, to: ProjectStatus) -> Result<ProjectStatus, TransitionError> {
        if self.can_transition_to(to) {
            Ok(to)
        } else {
            Err(TransitionError {
                entity: "project",
                from: self.to_string(),
                to: to.to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_is_allowed() {
        use TaskStatus::*;
        let path = [Todo, Ready, InProgress, Verifying, Done];
        for pair in path.windows(2) {
            assert!(pair[0].can_transition_to(pair[1]), "{:?}", pair);
        }
    }

    #[test]
    fn retry_path_is_allowed() {
        use TaskStatus::*;
        assert!(Verifying.can_transition_to(Failed));
        assert!(Failed.can_transition_to(Ready));
        assert!(Failed.can_transition_to(NeedsHuman));
    }

    #[test]
    fn an_interrupted_task_can_start_again() {
        use TaskStatus::*;
        assert!(InProgress.can_transition_to(Ready));
        assert!(Verifying.can_transition_to(Ready));
        assert!(!InProgress.can_transition_to(Done), "not without a check");
        assert!(!Blocked.can_transition_to(Done));
    }

    #[test]
    fn a_paused_task_goes_on_or_is_decided_about() {
        assert!(TaskStatus::InProgress.can_transition_to(TaskStatus::Paused));
        assert!(!TaskStatus::Paused.is_active() && !TaskStatus::Paused.is_terminal());
        for to in [TaskStatus::Ready, TaskStatus::Skipped, TaskStatus::Done] {
            assert!(TaskStatus::Paused.can_transition_to(to));
        }
        assert!(!TaskStatus::Paused.can_transition_to(TaskStatus::InProgress));
    }

    #[test]
    fn a_task_that_went_back_to_a_checkpoint_can_be_paused() {
        use TaskStatus::*;
        assert!(NeedsHuman.can_transition_to(Paused) && Failed.can_transition_to(Paused));
        for never in [Todo, Ready, Verifying, Done, Skipped, Blocked] {
            assert!(!never.can_transition_to(Paused), "{never}");
        }
    }

    #[test]
    fn cannot_skip_execution() {
        assert!(!TaskStatus::Todo.can_transition_to(TaskStatus::InProgress));
        assert!(!TaskStatus::Done.can_transition_to(TaskStatus::Ready));
        let err = TaskStatus::Skipped
            .transition(TaskStatus::Done)
            .unwrap_err();
        assert_eq!(err.to_string(), "cannot move task from skipped to done");
    }

    #[test]
    fn only_a_review_takes_a_finished_task_back() {
        use TaskStatus::*;
        assert!(!Done.can_transition_to(Skipped) && !Skipped.can_transition_to(Done));
        assert_eq!(Done.roll_back(), Ok(Skipped));
        assert_eq!(Skipped.bring_back(), Ok(Done));
        for s in TaskStatus::ALL {
            assert!(*s == Done || s.roll_back().is_err(), "{s}");
            assert!(*s == Skipped || s.bring_back().is_err(), "{s}");
        }
    }

    #[test]
    fn every_status_can_stay_put() {
        for s in TaskStatus::ALL {
            assert!(s.can_transition_to(*s));
        }
        for s in ProjectStatus::ALL {
            assert!(s.can_transition_to(*s));
        }
    }

    #[test]
    fn every_task_status_is_reachable() {
        for target in TaskStatus::ALL {
            if *target == TaskStatus::Todo {
                continue;
            }
            assert!(
                TaskStatus::ALL
                    .iter()
                    .any(|s| s != target && s.next_statuses().contains(target)),
                "{target} unreachable"
            );
        }
    }

    #[test]
    fn project_flow() {
        use ProjectStatus::*;
        for pair in [
            Draft,
            Planning,
            AwaitingApproval,
            Running,
            Paused,
            Running,
            Completed,
        ]
        .windows(2)
        {
            assert!(pair[0].can_transition_to(pair[1]), "{:?}", pair);
        }
        assert!(!Draft.can_transition_to(Completed));
        assert!(!Archived.can_transition_to(Running));
    }

    #[test]
    fn dependency_satisfaction() {
        assert!(TaskStatus::Done.satisfies_dependency());
        assert!(TaskStatus::Skipped.satisfies_dependency());
        assert!(!TaskStatus::NeedsHuman.satisfies_dependency());
    }
}
