//! Domain entities (section 3 of the spec).
//!
//! Ids are ULID strings and timestamps are Unix milliseconds. Both are
//! generated outside the domain (the store), so this module stays pure.

use serde::{Deserialize, Serialize};

use crate::enums::{
    BudgetScope, CheckpointKind, DecisionAuthor, DocumentKind, EventSource, JobSize,
    MilestoneStatus, ProjectStatus, RunExitStatus, RunKind, SessionHolder, SessionState, TaskSize,
    TaskStatus, TaskWay,
};
use crate::inbox::LinkKind;
use crate::plan::{Question, SizeAnswer};
use crate::settings::ProjectSettings;
use crate::verify::Report;

/// A ULID string identifying an entity.
pub type Id = String;

/// Unix time in milliseconds.
pub type Timestamp = i64;

/// A group of projects with shared defaults and budget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Workspace {
    /// Entity id.
    pub id: Id,
    /// Display name.
    pub name: String,
    /// Free-text description.
    pub description: String,
    /// Defaults applied to new projects (JSON object).
    pub default_settings: serde_json::Value,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// A codebase on disk managed by Lodestone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Project {
    /// Entity id.
    pub id: Id,
    /// Owning workspace.
    pub workspace_id: Id,
    /// Display name.
    pub name: String,
    /// Absolute folder on disk.
    pub root_path: String,
    /// Optional hint about the stack ("Rust + React").
    pub stack_hint: String,
    /// Start of its task keys (`BIL` in `BIL-32`), unique in the workspace.
    pub key_prefix: String,
    /// Lifecycle status.
    pub status: ProjectStatus,
    /// Why it has this status, when there is something to say.
    pub status_reason: Option<String>,
    /// Settings (models, budgets, permissions, retries).
    pub settings: ProjectSettings,
    /// When the user allowed the project's own commands to run. Nothing of it runs before that.
    pub trusted_at: Option<Timestamp>,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// One project depends on another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectLink {
    /// ULID.
    pub id: Id,
    /// The project that gives something: code, an API, or events.
    pub from_id: Id,
    /// The project that uses it.
    pub to_id: Id,
    /// How.
    pub kind: LinkKind,
    /// What it is about, such as `@acme/money`.
    pub title: String,
    /// The contract note: what the two agreed on. Can be empty.
    pub note: String,
    /// The tasks that touch it, by project and key.
    pub tasks: Vec<LinkedTask>,
    /// Creation time.
    pub created_at: Timestamp,
}

/// A task that touches a link, as far as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LinkedTask {
    /// The task.
    pub id: Id,
    /// Its project.
    pub project_id: Id,
    /// Its short name, e.g. `BIL-32`.
    pub key: String,
    /// Its title.
    pub title: String,
    /// Its status.
    pub status: TaskStatus,
}

/// When a task was really worked on, from its first run to its last. Pauses in between are not left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TaskTimes {
    /// The task.
    pub task_id: Id,
    /// When its first run started.
    pub from: Timestamp,
    /// When its last run ended. `None` while one goes on.
    pub until: Option<Timestamp>,
}

/// Work that a project was asked for and that is not planned yet. Nobody has looked at the code for it, so it
/// says nothing about files, and nothing starts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TaskDraft {
    /// ULID.
    pub id: Id,
    /// The project.
    pub project_id: Id,
    /// Title.
    pub title: String,
    /// What to do.
    pub description: String,
    /// How to see that it is done.
    pub done_when: Vec<String>,
    /// Creation time.
    pub created_at: Timestamp,
}

impl TaskDraft {
    /// Whether a request asks for this work: its title is one of the lines. The user can have changed the rest.
    pub fn is_in(&self, request: &str) -> bool {
        request.lines().any(|line| line.trim() == self.title.trim())
    }
}

/// Metadata for a document file. The file on disk is the source of truth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Document {
    /// Entity id.
    pub id: Id,
    /// Owning project.
    pub project_id: Id,
    /// What the document is.
    pub kind: DocumentKind,
    /// Path relative to the project root.
    pub path: String,
    /// Increments on every saved edit.
    pub version: i64,
    /// Approved by the user.
    pub approved: bool,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// A group of tasks with one goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Milestone {
    /// Entity id.
    pub id: Id,
    /// Owning project.
    pub project_id: Id,
    /// Short title.
    pub title: String,
    /// What finishing the milestone achieves.
    pub goal: String,
    /// Position among the project's milestones.
    pub order: i64,
    /// The git branch that its plan's work is for.
    pub branch: String,
    /// Finished work comes into the user's own folder, not committed. If not, the branch collects its commits.
    pub in_folder: bool,
    /// Names its plan, when several plans can be on one branch.
    pub plan: Option<Id>,
    /// Status.
    pub status: MilestoneStatus,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// One unit of work for one fresh Claude Code session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Task {
    /// Entity id.
    pub id: Id,
    /// Short name shown to the user, e.g. `BIL-32`.
    pub key: String,
    /// Owning project.
    pub project_id: Id,
    /// Owning milestone, if any.
    pub milestone_id: Option<Id>,
    /// Short title (also the commit message).
    pub title: String,
    /// What to build.
    pub description: String,
    /// Tags such as `ui`, `auth`, `db`, `research`.
    pub tags: Vec<String>,
    /// Relative size.
    pub size: TaskSize,
    /// How much is done around the work.
    #[serde(default)]
    pub way: TaskWay,
    /// Globs the task may edit.
    pub scope_paths: Vec<String>,
    /// Files the task should read first.
    pub context_files: Vec<String>,
    /// Checks that decide whether the task is done.
    pub acceptance_criteria: Vec<String>,
    /// Ids of tasks that must be `done` first.
    pub depends_on: Vec<Id>,
    /// Model override for execute runs.
    pub model: Option<String>,
    /// Planner's token estimate.
    pub token_estimate: i64,
    /// Status.
    pub status: TaskStatus,
    /// Execute attempts so far.
    pub attempts: i64,
    /// At most 5 lines written after the task finishes.
    pub summary: Option<String>,
    /// Position within the milestone.
    pub order: i64,
    /// Commit created for the task, once done.
    pub commit_sha: Option<String>,
    /// Why the task needs a person, when `needs_human` or `failed`.
    pub status_reason: Option<String>,
    /// What the person said when they asked for another try.
    pub feedback: Option<String>,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// Token counters for a run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Usage {
    /// Uncached input tokens.
    pub input_tokens: i64,
    /// Output tokens.
    pub output_tokens: i64,
    /// Tokens read from the prompt cache.
    pub cache_read_tokens: i64,
    /// Tokens written to the prompt cache.
    pub cache_write_tokens: i64,
    /// Cost in USD, when the stream reports it.
    pub cost_usd: f64,
}

impl Usage {
    /// Adds another usage record to this one.
    pub fn add(&mut self, other: &Usage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cache_read_tokens += other.cache_read_tokens;
        self.cache_write_tokens += other.cache_write_tokens;
        self.cost_usd += other.cost_usd;
    }

    /// Tokens counted against budgets: input + output + cache writes, plus
    /// cache reads scaled by `cache_read_weight`.
    pub fn weighted_tokens(&self, cache_read_weight: f64) -> i64 {
        let reads = (self.cache_read_tokens as f64 * cache_read_weight).round() as i64;
        self.input_tokens + self.output_tokens + self.cache_write_tokens + reads
    }
}

/// One Claude Code session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Run {
    /// Entity id.
    pub id: Id,
    /// Owning project.
    pub project_id: Id,
    /// Task, for task runs; `None` for planning runs.
    pub task_id: Option<Id>,
    /// What the run was for.
    pub kind: RunKind,
    /// Model alias or id requested.
    pub model: String,
    /// Claude Code session id, once known.
    pub session_id: Option<String>,
    /// Start time.
    pub started_at: Timestamp,
    /// End time, once finished.
    pub ended_at: Option<Timestamp>,
    /// How it ended.
    pub exit_status: RunExitStatus,
    /// Token usage.
    pub usage: Usage,
    /// Raw stream-json log file.
    pub log_path: Option<String>,
    /// Error message, if it failed.
    pub error: Option<String>,
    /// What the verifier found about its work, for a run that did a task.
    pub report: Option<Report>,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// Something the user says to the sessions that work on a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TaskMessage {
    /// Entity id.
    pub id: Id,
    /// The task.
    pub task_id: Id,
    /// The words.
    pub text: String,
    /// When the user sent it.
    pub sent_at: Timestamp,
    /// When a session first read it. `None` while it waits.
    pub heard_at: Option<Timestamp>,
}

/// The files of a task as they were after a step of its session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Checkpoint {
    /// Entity id.
    pub id: Id,
    /// The task.
    pub task_id: Id,
    /// The run whose session worked on it then.
    pub run_id: Id,
    /// Why it was taken.
    pub kind: CheckpointKind,
    /// The attempt, counted from 1.
    pub attempt: i64,
    /// The commit with the files. It is on no branch, and goes with the task's folder.
    pub commit_sha: String,
    /// The tool call after which it was taken.
    pub call: Option<String>,
    /// Claude Code's name for the last line of the session's own conversation then, not of a subagent's.
    /// The session can go on from there.
    pub message: Option<String>,
    /// The paths that changed since the checkpoint before, with `/`.
    pub files: Vec<String>,
    /// When the files were like this.
    pub created_at: Timestamp,
}

/// A token limit at one scope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Budget {
    /// Entity id.
    pub id: Id,
    /// Level the budget applies at.
    pub scope: BudgetScope,
    /// Workspace or project id; `None` for daily.
    pub scope_id: Option<Id>,
    /// Token limit.
    pub limit_tokens: i64,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// A recorded design or implementation decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Decision {
    /// Entity id.
    pub id: Id,
    /// Owning project.
    pub project_id: Id,
    /// Task it was made in, if any.
    pub task_id: Option<Id>,
    /// Short title.
    pub title: String,
    /// Why.
    pub rationale: String,
    /// Who recorded it.
    pub created_by: DecisionAuthor,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

/// Something that a session wants to do and only the user can judge. It waits for the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Permission {
    /// Entity id.
    pub id: Id,
    /// The run whose session asks.
    pub run_id: Id,
    /// Its task.
    pub task_id: Id,
    /// The key of the task.
    pub task_key: String,
    /// The project.
    pub project_id: Id,
    /// The name of the project.
    pub project: String,
    /// The workspace of the project.
    pub workspace_id: Id,
    /// The tool it wants to use.
    pub tool: String,
    /// The command, or the file.
    pub what: String,
    /// Why only the user can know.
    pub why: String,
    /// When it asked.
    pub asked_at: Timestamp,
    /// Without an answer until then, the answer is no.
    pub until: Timestamp,
}

/// A question about the request, and what the user chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AskedQuestion {
    /// The question with its options.
    pub asked: Question,
    /// What the user chose or wrote, once they did.
    pub answer: Option<String>,
}

impl AskedQuestion {
    /// What the plan is made with: the user's choice, or else the default.
    pub fn answer_or_default(&self) -> &str {
        self.answer.as_deref().unwrap_or(&self.asked.default_option)
    }

    /// The user wrote the answer: it is none of the options.
    pub fn is_own(&self) -> bool {
        let own = |answer: &String| !self.asked.options.contains(answer);
        self.answer.as_ref().is_some_and(own)
    }
}

/// The request a project is planning, once it is sized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlanDraft {
    /// The project. It plans one request at a time.
    pub project_id: Id,
    /// What the user wants to build or change.
    pub request: String,
    /// How Claude Code sized it.
    pub answer: SizeAnswer,
    /// The size to plan for: the answer's, or the user's own choice.
    pub size: JobSize,
    /// What must be known before planning. `None` until it is asked; empty when nothing is unclear.
    pub questions: Option<Vec<AskedQuestion>>,
    /// What the user wrote besides them, for every run that plans.
    #[serde(default)]
    pub notes: String,
    /// The user changed the tasks by hand.
    #[serde(default)]
    pub roadmap_own: bool,
    /// When the writing of its documents began. `None` when they are not written for this request
    /// and these answers.
    pub documents_at: Option<Timestamp>,
    /// When the writing of its roadmap began. A document that changed later is not in the roadmap.
    /// `None` when there is none for this size.
    pub roadmap_at: Option<Timestamp>,
    /// When the user approved it. Its tasks exist since then, and it can no longer be changed.
    pub approved_at: Option<Timestamp>,
    /// When it was sized.
    pub created_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
}

impl PlanDraft {
    /// The size by which the number of its tasks is checked. The user may have as many as they want.
    pub fn size_to_check(&self) -> JobSize {
        match self.roadmap_own {
            true => JobSize::Large,
            false => self.size,
        }
    }
}

/// A session of a tool, such as Claude Code, in the folder of a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ToolSession {
    /// Entity id.
    pub id: Id,
    /// The task.
    pub task_id: Id,
    /// The program, such as `claude_code`.
    pub tool: String,
    /// How the program calls it. `None` until it began.
    pub tool_session: Option<String>,
    /// The folder it works in.
    pub folder: String,
    /// Whether it goes on.
    pub state: SessionState,
    /// Who works in the folder.
    pub holder: SessionHolder,
    /// The run that stands for it, when the user made it.
    pub run_id: Option<Id>,
    /// Its process, while the user holds it.
    pub pid: Option<i64>,
    /// When it began.
    pub created_at: Timestamp,
    /// When something changed last.
    pub updated_at: Timestamp,
}

/// An append-only activity record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Event {
    /// Entity id.
    pub id: Id,
    /// Project, if any.
    pub project_id: Option<Id>,
    /// Task, if any.
    pub task_id: Option<Id>,
    /// The task's key as it is now, e.g. `BIL-32`.
    pub task_key: Option<String>,
    /// Event kind, e.g. `task.status_changed`.
    pub kind: String,
    /// Who it is from.
    pub source: EventSource,
    /// Kind-specific data.
    pub payload: serde_json::Value,
    /// Creation time.
    pub created_at: Timestamp,
    /// Same as `created_at` (events never change).
    pub updated_at: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_tokens_scales_cache_reads() {
        let u = Usage {
            input_tokens: 100,
            output_tokens: 50,
            cache_read_tokens: 1000,
            cache_write_tokens: 10,
            cost_usd: 0.0,
        };
        assert_eq!(u.weighted_tokens(0.1), 260);
        assert_eq!(u.weighted_tokens(0.0), 160);
        assert_eq!(u.weighted_tokens(1.0), 1160);
    }

    #[test]
    fn usage_add_sums_fields() {
        let mut a = Usage {
            input_tokens: 1,
            output_tokens: 2,
            cache_read_tokens: 3,
            cache_write_tokens: 4,
            cost_usd: 0.5,
        };
        a.add(&a.clone());
        assert_eq!(a.input_tokens, 2);
        assert_eq!(a.cache_write_tokens, 8);
        assert!((a.cost_usd - 1.0).abs() < f64::EPSILON);
    }
}
