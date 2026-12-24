//! Change sets: one request for several projects of a workspace, with one part for each project.

pub mod answer;
pub mod order;
pub mod together;

use serde::{Deserialize, Serialize};

use crate::entities::{Id, LinkedTask, Timestamp};
use crate::enums::{ParseEnumError, TaskSize, TaskStatus};
use crate::plan::PlannedTask;

/// Longest request, in characters.
pub const MAX_REQUEST: usize = 20_000;

string_enum! {
    /// How far a change set is.
    pub enum ChangeSetState {
        /// Described, and not planned yet.
        Described => "described",
        /// Planned. It waits for the user, and no task exists.
        Planned => "planned",
        /// Approved. Every part has its task, and nothing in it can be changed any more.
        Approved => "approved",
    }
}

/// One request for several projects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChangeSet {
    /// ULID.
    pub id: Id,
    /// The workspace of all its projects.
    pub workspace_id: Id,
    /// What the user wants to change.
    pub request: String,
    /// A short name for it. Empty until it is planned.
    pub title: String,
    /// What the projects agree on, so that their parts fit together. Empty until it is planned.
    pub contract: String,
    /// How far it is.
    pub state: ChangeSetState,
    /// Why it could not be planned the last time.
    pub problem: Option<String>,
    /// One for each project that the user chose, in the order they run once it is planned.
    pub parts: Vec<ChangePart>,
    /// What the user said about the plan, and what Claude Code answered, the oldest first.
    pub talk: Vec<ChangeTalk>,
    /// Grows with every change of it, so that nobody approves what they have not seen.
    pub version: i64,
    /// When the user first started its tasks together.
    pub started_at: Option<Timestamp>,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// Something that the user said about a plan, so that it was changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChangeTalk {
    /// What the user wrote.
    pub wish: String,
    /// What Claude Code said to it. It can be empty.
    pub answer: String,
    /// When the plan was changed.
    pub created_at: Timestamp,
}

/// What a change set means for one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChangePart {
    /// The project.
    pub project_id: Id,
    /// Why it changes, or why it does not. Empty until it is planned.
    pub why: String,
    /// What to do there. `None` when the project stays as it is, and until it is planned.
    pub plan: Option<PartPlan>,
    /// The projects whose parts must be done first.
    pub waits_for: Vec<Id>,
    /// Whether it depends on another part that also depends on it. Such parts run one after the other.
    pub in_circle: bool,
    /// Its task, once the change set is approved. `None` then when the task was deleted.
    pub task: Option<LinkedTask>,
    /// What the user decided about its work. `None` while there is no work to decide about.
    pub verdict: Option<WorkVerdict>,
}

/// What the user decided about the work in one project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum WorkVerdict {
    /// Nothing yet.
    Waiting,
    /// It is good.
    Approved,
    /// It was taken off the branch.
    RolledBack,
}

impl WorkVerdict {
    /// What counts for a task as it is now. A decision about another commit than the task has is none.
    pub fn of(
        status: TaskStatus,
        commit: Option<&str>,
        approved: Option<&str>,
        rolled_back: Option<&str>,
    ) -> Option<Self> {
        let commit = Some(commit?);
        match status {
            TaskStatus::Done if approved == commit => Some(Self::Approved),
            TaskStatus::Done => Some(Self::Waiting),
            TaskStatus::Skipped if rolled_back == commit => Some(Self::RolledBack),
            _ => None,
        }
    }
}

/// The work in one project that the user looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReviewedWork {
    /// The project.
    pub project_id: Id,
    /// The commit that was on the screen.
    pub commit: String,
}

/// The one task of a part, for one fresh Claude Code session in that project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct PartPlan {
    /// Short title on one line. It becomes the commit message.
    pub title: String,
    /// What to build. The session that does the task sees this, the contract, and nothing else of the plan.
    pub description: String,
    /// Areas the task touches, such as `ui`, `auth` or `db`. Never `research`: every task here changes its project.
    pub tags: Vec<String>,
    /// Relative size.
    pub size: TaskSize,
    /// Globs the task may edit, relative to its project, such as `src/invoice/**`. At least one,
    /// and never the whole project.
    pub scope_paths: Vec<String>,
    /// Files to read first, relative to its project.
    pub context_files: Vec<String>,
    /// Checks that decide whether the task is done. At least one, each one testable inside its project.
    pub acceptance_criteria: Vec<String>,
    /// Estimated tokens for the task.
    pub token_estimate: i64,
}

impl PartPlan {
    /// The same as a task of a plan. `id` names it in what the checks say.
    pub fn as_planned(&self, id: &str) -> PlannedTask {
        let part = self.clone();
        PlannedTask {
            id: id.to_owned(),
            title: part.title,
            description: part.description,
            tags: part.tags,
            size: part.size,
            scope_paths: part.scope_paths,
            context_files: part.context_files,
            acceptance_criteria: part.acceptance_criteria,
            depends_on: vec![],
            token_estimate: part.token_estimate,
        }
    }

    /// What the task's session is told: its own part, and what all parts agree on.
    pub fn description_with(&self, title: &str, contract: &str) -> String {
        let own = self.description.trim();
        if contract.trim().is_empty() {
            return own.to_owned();
        }
        format!(
            "{own}\n\nThis is one part of a change in several projects: {title}. This is what the projects agree on. \
             Keep to it exactly, because the other parts do too:\n\n{}",
            contract.trim()
        )
    }
}

/// A change set as Claude Code planned it, checked, with the projects by their ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePlan {
    /// A short name for it.
    pub title: String,
    /// What the projects agree on.
    pub contract: String,
    /// Every project that was looked at. Those that change stand in the order in which it is best to change them.
    pub parts: Vec<PlannedChange>,
}

/// What was planned for one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedChange {
    /// The project.
    pub project_id: Id,
    /// Why it changes, or why it does not.
    pub why: String,
    /// What to do there. `None` when it stays as it is.
    pub plan: Option<PartPlan>,
}

/// The request without spaces around it, or why it cannot be planned.
pub fn check_request(request: &str) -> Result<String, String> {
    let request = request.trim();
    if request.is_empty() {
        return Err("Write what should change first.".into());
    }
    if request.chars().count() > MAX_REQUEST {
        return Err(format!(
            "A request can have at most {MAX_REQUEST} characters."
        ));
    }
    Ok(request.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part() -> PartPlan {
        PartPlan {
            title: "Rename the field".into(),
            description: "Rename `amount`.\n".into(),
            tags: vec![],
            size: TaskSize::S,
            scope_paths: vec!["src/**".into()],
            context_files: vec![],
            acceptance_criteria: vec!["It is renamed.".into()],
            token_estimate: 40_000,
        }
    }

    #[test]
    fn a_task_is_told_what_the_projects_agree_on() {
        let told = part().description_with("Rename amount", " The field is `amountMinor`.\n");
        assert!(told.starts_with(
            "Rename `amount`.\n\nThis is one part of a change in several projects: Rename amount."
        ));
        assert!(told.ends_with("\n\nThe field is `amountMinor`."));
        assert_eq!(part().description_with("x", " \n"), "Rename `amount`.");
    }

    #[test]
    fn a_request_says_something_and_not_too_much() {
        assert_eq!(check_request(" Rename it \n").unwrap(), "Rename it");
        assert!(check_request(" \n").is_err());
        assert!(check_request(&"é".repeat(MAX_REQUEST)).is_ok());
        assert!(check_request(&"é".repeat(MAX_REQUEST + 1))
            .unwrap_err()
            .contains("20000"));
    }

    #[test]
    fn a_verdict_counts_only_for_its_own_commit() {
        use WorkVerdict::*;
        let of = |status, approved, back| WorkVerdict::of(status, Some("a1"), approved, back);
        assert_eq!(of(TaskStatus::Done, None, None), Some(Waiting));
        assert_eq!(of(TaskStatus::Done, Some("a1"), None), Some(Approved));
        assert_eq!(of(TaskStatus::Done, Some("b2"), None), Some(Waiting));
        assert_eq!(of(TaskStatus::Skipped, None, Some("a1")), Some(RolledBack));
        assert_eq!(of(TaskStatus::Skipped, None, None), None);
        assert_eq!(of(TaskStatus::InProgress, Some("a1"), None), None);
        assert_eq!(WorkVerdict::of(TaskStatus::Done, None, None, None), None);
    }
}
