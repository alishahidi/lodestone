//! Pure domain types, statuses and state machines for Lodestone. No IO, no async.
//!
//! All business rules that do not need IO live here so they can be unit
//! tested in isolation: status transitions, task readiness, plan checks and
//! settings defaults, and which files a task may change.

pub mod attached;
pub mod entities;
#[macro_use]
pub mod enums;
pub mod branches;
pub mod changes;
pub mod code;
pub mod conflicts;
pub mod critical;
pub mod design;
pub mod detect;
pub mod facts;
pub mod fingerprint;
pub mod git_now;
pub mod inbox;
pub mod keys;
pub mod library;
pub mod links;
pub mod messages;
pub mod packet;
pub mod plan;
pub mod purposes;
pub mod readiness;
pub mod report;
pub mod research;
pub mod scope;
pub mod settings;
pub mod state;
pub mod text;
pub mod tokens;
pub mod understand;
pub mod verify;
pub mod walk;
pub mod watch;

pub use attached::{AttachedFile, AttachedTo};
pub use branches::{BranchChoice, BranchSettings, Finish, GitWords, ProjectBranch, PullState};
pub use changes::{
    ChangePart, ChangePlan, ChangeSet, ChangeSetState, ChangeTalk, PartPlan, PlannedChange,
    ReviewedWork, WorkVerdict,
};
pub use critical::{critical_path, CriticalPath};
pub use entities::*;
pub use enums::*;
pub use git_now::{Fact, GitNow, NextStep};
pub use inbox::{
    Addition, Confidence, InboxDrop, InboxKind, InboxState, ItemEdit, LinkKind, Material,
    MaterialContent, Overlap, Proposal, ProposalDraft, ProposalState, Removal,
};
pub use library::{
    InstructionFile, InstructionSource, ItemBody, ItemFile, LibraryItem, LibraryKind,
    LibrarySource, McpServer, SourceKind,
};
pub use links::{FoundDraft, FoundLink, LinkCall, LinkCalls, LinkDraft};
pub use messages::{MessageState, ProjectMessage, ToldProject};
pub use report::{project_report, Effort, Failure, ProjectReport, TaskReport};
pub use research::ResearchNote;
pub use settings::{BudgetRules, ProjectSettings, VerifyCommands, MODEL_LADDER};
pub use state::TransitionError;
