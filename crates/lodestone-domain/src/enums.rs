//! Status and kind enums shared across Lodestone.
//!
//! Every enum serializes as `snake_case` and round-trips through
//! [`std::fmt::Display`] / [`std::str::FromStr`], which is how the store
//! persists them as TEXT.

use serde::{Deserialize, Serialize};

/// Error returned when a string does not name a known enum variant.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown {kind} value: {value:?}")]
pub struct ParseEnumError {
    /// The enum being parsed, e.g. `TaskStatus`.
    pub kind: &'static str,
    /// The rejected input.
    pub value: String,
}

/// Declares a `snake_case` string enum with `as_str`, `ALL`, `Display` and `FromStr`.
macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident => $text:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "specta", derive(specta::Type))]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $( $(#[$vmeta])* #[serde(rename = $text)] $variant ),+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The stable string form used in the database and over IPC.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = ParseEnumError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($text => Ok($name::$variant),)+
                    _ => Err(ParseEnumError { kind: stringify!($name), value: s.to_owned() }),
                }
            }
        }
    };
}

string_enum! {
    /// Lifecycle of a project.
    pub enum ProjectStatus {
        /// Created, nothing planned yet.
        Draft => "draft",
        /// Planner runs in progress.
        Planning => "planning",
        /// Plan written; waiting for the user to approve.
        AwaitingApproval => "awaiting_approval",
        /// The orchestrator is executing tasks.
        Running => "running",
        /// Stopped by the user or a budget threshold; can resume.
        Paused => "paused",
        /// Every task is finished.
        Completed => "completed",
        /// Hidden from the active list.
        Archived => "archived",
    }
}

string_enum! {
    /// Kind of a project document under `.lodestone/docs/`.
    pub enum DocumentKind {
        /// Stack, conventions, forbidden actions, testing policy.
        Rules => "rules",
        /// Product requirements.
        Prd => "prd",
        /// Components, data model, folder structure.
        Architecture => "architecture",
        /// Milestones and tasks.
        Roadmap => "roadmap",
        /// Decision log.
        Decisions => "decisions",
        /// A research note.
        Research => "research",
    }
}

string_enum! {
    /// Status of a milestone.
    pub enum MilestoneStatus {
        /// No task started.
        Todo => "todo",
        /// At least one task started.
        InProgress => "in_progress",
        /// Every task finished.
        Done => "done",
    }
}

string_enum! {
    /// Relative size of a task; drives `--max-turns`.
    pub enum TaskSize {
        /// Extra small.
        Xs => "xs",
        /// Small.
        S => "s",
        /// Medium.
        M => "m",
        /// Large.
        L => "l",
    }
}

string_enum! {
    /// How a task goes on after its files went back to a checkpoint.
    pub enum GoBack {
        /// Paused: the same session can go on, and is told that its files are older than it thinks.
        Files => "files",
        /// With a copy of the session that ends at the checkpoint.
        Fork => "fork",
        /// With a new session.
        Retry => "retry",
    }
}

string_enum! {
    /// Status of a task. See [`crate::task_state`] for the allowed transitions.
    pub enum TaskStatus {
        /// Waiting on dependencies or not yet considered.
        Todo => "todo",
        /// Dependencies done; can be picked by the scheduler.
        Ready => "ready",
        /// An execute run is active.
        InProgress => "in_progress",
        /// The verifier is checking the result.
        Verifying => "verifying",
        /// Stopped by the user between two steps. Its folder and its session wait.
        Paused => "paused",
        /// Verified and committed.
        Done => "done",
        /// The last attempt failed; may be retried.
        Failed => "failed",
        /// Cannot proceed because a dependency failed or was skipped.
        Blocked => "blocked",
        /// Out of attempts or reported a blocker; a person must decide.
        NeedsHuman => "needs_human",
        /// The user chose not to run it.
        Skipped => "skipped",
    }
}

string_enum! {
    /// What a Claude Code run was for.
    pub enum RunKind {
        /// Sizes the user's prompt.
        Route => "route",
        /// Produces planning docs and tasks.
        Plan => "plan",
        /// Implements a task.
        Execute => "execute",
        /// Acceptance review of a finished task.
        Verify => "verify",
        /// Design review of a UI task.
        Review => "review",
        /// Says in one line what files of the project are for.
        Summarize => "summarize",
        /// Says whether a session still works on its task.
        Watch => "watch",
        /// Researches a library or topic before execution.
        Research => "research",
    }
}

string_enum! {
    /// Why a checkpoint of a task's files was taken.
    pub enum CheckpointKind {
        /// A session was about to begin.
        Start => "start",
        /// A tool changed files.
        Edit => "edit",
        /// The user was about to go back to an earlier one.
        Before => "before",
    }
}

string_enum! {
    /// How a run ended.
    pub enum RunExitStatus {
        /// Still running.
        Running => "running",
        /// Claude reported success.
        Success => "success",
        /// Claude reported an error or the process failed.
        Failed => "failed",
        /// Cancelled by the user or by pause.
        Cancelled => "cancelled",
        /// Stopped between two steps by the user. Its session can go on.
        Paused => "paused",
        /// The app stopped while the run was live (found at startup).
        Interrupted => "interrupted",
        /// The same tool error repeated three times.
        LoopDetected => "loop_detected",
        /// A budget reached its stop threshold.
        BudgetStopped => "budget_stopped",
        /// The drift check found the run off track twice in a row.
        Drifted => "drifted",
        /// `--max-turns` was reached.
        MaxTurns => "max_turns",
    }
}

string_enum! {
    /// Level a budget applies at.
    pub enum BudgetScope {
        /// Everything on this computer in one calendar day.
        Daily => "daily",
        /// All projects in a workspace, in one calendar month.
        Workspace => "workspace",
        /// One project, in one calendar month.
        Project => "project",
        /// Each task of a project, however long it takes.
        Task => "task",
    }
}

string_enum! {
    /// Who recorded a decision.
    pub enum DecisionAuthor {
        /// A planning run.
        Planner => "planner",
        /// An execute run (via the MCP `log_decision` tool).
        Executor => "executor",
        /// The user, from the UI.
        User => "user",
    }
}

string_enum! {
    /// What came of a question to the user.
    pub enum Answer {
        /// The user allowed it, this once.
        Allowed => "allowed",
        /// The user said no.
        Denied => "denied",
        /// Nobody answered in time.
        Expired => "expired",
        /// The session does not wait for it any more.
        Withdrawn => "withdrawn",
    }
}

string_enum! {
    /// Where a skill comes from.
    pub enum SkillSource {
        /// Shipped with Lodestone.
        Builtin => "builtin",
        /// A folder the user pointed to.
        LocalFolder => "local_folder",
        /// A git repository the user added.
        Git => "git",
    }
}

string_enum! {
    /// Size verdict from the router.
    pub enum JobSize {
        /// One task, run immediately.
        Small => "small",
        /// Short plan of 3–8 tasks; approval required.
        Medium => "medium",
        /// Full planning pipeline; approval required.
        Large => "large",
    }
}

string_enum! {
    /// Claude Code permission mode for a run.
    pub enum PermissionMode {
        /// Read-only planning.
        Plan => "plan",
        /// Whatever is not allowed already is refused.
        DontAsk => "dontAsk",
        /// Edits are accepted; other tools follow the allowlist.
        AcceptEdits => "acceptEdits",
        /// Bypass every permission check ("Full autonomy").
        BypassPermissions => "bypassPermissions",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_status_round_trips_through_str() {
        for s in TaskStatus::ALL {
            assert_eq!(s.as_str().parse::<TaskStatus>(), Ok(*s));
        }
    }

    #[test]
    fn serde_matches_as_str() {
        for s in TaskStatus::ALL {
            assert_eq!(
                serde_json::to_string(s).unwrap(),
                format!("\"{}\"", s.as_str())
            );
        }
        assert_eq!(
            serde_json::to_string(&PermissionMode::AcceptEdits).unwrap(),
            "\"acceptEdits\""
        );
    }

    #[test]
    fn unknown_value_is_an_error() {
        let err = "nope".parse::<RunKind>().unwrap_err();
        assert_eq!(err.kind, "RunKind");
        assert_eq!(err.value, "nope");
    }
}
