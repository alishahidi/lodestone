//! The plan format: what Claude Code answers when it sizes a request, asks questions and writes
//! a roadmap.
//!
//! The JSON Schemas are made from these types, and the doc comments become the descriptions the
//! model reads. So they are written for the model: keep them short and exact. [`check`] holds
//! the rules a schema cannot express.

pub mod check;

use serde::{Deserialize, Serialize};

use crate::enums::{JobSize, TaskSize};

/// How big a request is, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct SizeAnswer {
    /// The size that fits the request.
    pub size: JobSize,
    /// 1 to 5 short reasons for the size, one line each.
    pub reasons: Vec<String>,
    /// Areas the request touches, such as `ui`, `auth`, `db` or `research`.
    pub tags: Vec<String>,
    /// What the request would cost at each size.
    pub token_estimates: SizeEstimates,
}

/// Estimated tokens for the whole request at each size. A bigger size never costs less.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct SizeEstimates {
    /// As one task.
    pub small: i64,
    /// As a short plan.
    pub medium: i64,
    /// With questions, documents and a roadmap.
    pub large: i64,
}

/// What must be known before planning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct QuestionsAnswer {
    /// At most 5 questions, the most important first. Empty when nothing is unclear.
    pub questions: Vec<Question>,
}

/// One question with ready-made answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// The question, in plain words.
    pub question: String,
    /// 2 to 4 different answers to choose from.
    pub options: Vec<String>,
    /// The answer used when the user does not choose. Exactly one of `options`.
    pub default_option: String,
}

/// The documents that guide the work on a request, each in Markdown with a title on its first line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DocumentsAnswer {
    /// `RULES.md`: stack, conventions, commands, what is forbidden, what must be tested.
    pub rules: String,
    /// `PRD.md`: what the request must achieve.
    pub prd: String,
    /// `ARCHITECTURE.md`: the parts, data and contracts, and what changes in them.
    pub architecture: String,
}

/// Milestones and tasks for a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Roadmap {
    /// The sum of the milestones' estimates.
    pub token_estimate: i64,
    /// Milestones in the order they are reached.
    pub milestones: Vec<PlannedMilestone>,
}

/// A group of tasks with one goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct PlannedMilestone {
    /// Short title.
    pub title: String,
    /// What finishing the milestone achieves.
    pub goal: String,
    /// The sum of its tasks' estimates.
    pub token_estimate: i64,
    /// Its tasks, at least one.
    pub tasks: Vec<PlannedTask>,
}

/// One unit of work for one fresh Claude Code session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct PlannedTask {
    /// Name of the task inside this plan, such as `T1`. Unique in the whole plan.
    pub id: String,
    /// Short title on one line. It becomes the commit message.
    pub title: String,
    /// What to build. The session that does the task knows nothing else about the plan.
    pub description: String,
    /// Areas the task touches, such as `ui`, `auth`, `db` or `research`.
    pub tags: Vec<String>,
    /// Relative size.
    pub size: TaskSize,
    /// Globs the task may edit, relative to the project, such as `src/invoice/**`. At least one,
    /// and never the whole project. Empty only for a task tagged `research`, which changes nothing.
    pub scope_paths: Vec<String>,
    /// Files to read first, relative to the project.
    pub context_files: Vec<String>,
    /// Checks that decide whether the task is done. At least one, each one testable.
    pub acceptance_criteria: Vec<String>,
    /// Ids of the tasks in this plan that must be done first. No circles.
    pub depends_on: Vec<String>,
    /// Estimated tokens for the task.
    pub token_estimate: i64,
}

impl Roadmap {
    /// Every task, in milestone order.
    pub fn tasks(&self) -> impl Iterator<Item = &PlannedTask> {
        self.milestones.iter().flat_map(|m| &m.tasks)
    }

    /// Makes every estimate of the plan the sum of what is in it.
    pub fn add_up(&mut self) {
        for milestone in &mut self.milestones {
            let all = milestone.tasks.iter().map(|t| t.token_estimate);
            milestone.token_estimate = all.fold(0, i64::saturating_add);
        }
        let all = self.milestones.iter().map(|m| m.token_estimate);
        self.token_estimate = all.fold(0, i64::saturating_add);
    }
}
