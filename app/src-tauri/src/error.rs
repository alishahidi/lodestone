//! The error every command returns: `{ code, message, details? }`.
//!
//! `message` is written for people and shown as-is in the UI; `details`
//! carries technical context for the "Show details" disclosure.

use lodestone_domain::RunExitStatus;
use lodestone_files::FileError;
use lodestone_git::GitError;
use lodestone_inbox::InboxError;
use lodestone_library::LibraryError;
use lodestone_orchestrator::run::TaskError;
use lodestone_planner::approve::ApprovalError;
use lodestone_planner::changes::ChangeSetError;
use lodestone_planner::documents::DocumentError;
use lodestone_planner::run::PlanningError;
use lodestone_store::StoreError;
use serde::Serialize;

/// Error returned by every Tauri command.
#[derive(Debug, Clone, Serialize, specta::Type, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    /// Stable machine-readable code, e.g. `not_found`.
    pub code: String,
    /// Readable message for the UI.
    pub message: String,
    /// Optional technical details.
    pub details: Option<String>,
}

impl AppError {
    /// Builds an error.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            details: None,
        }
    }

    /// Adds technical details.
    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        self.details = Some(details.into());
        self
    }

    /// `claude` could not be found.
    pub fn claude_missing() -> Self {
        Self::new(
            "claude_missing",
            "Claude Code isn't installed or couldn't be found. Open Setup to fix it.",
        )
    }
}

impl From<StoreError> for AppError {
    fn from(e: StoreError) -> Self {
        match &e {
            StoreError::NotFound { entity, .. } => {
                AppError::new("not_found", format!("That {entity} no longer exists."))
                    .with_details(e.to_string())
            }
            StoreError::Invalid(msg) => AppError::new("invalid", msg.clone()),
            StoreError::Transition(t) => AppError::new(
                "invalid_transition",
                format!("This {} can't move from {} to {}.", t.entity, t.from, t.to),
            ),
            _ => AppError::new("storage", "Lodestone couldn't read or write its database.")
                .with_details(e.to_string()),
        }
    }
}

impl From<lodestone_runner::RunnerError> for AppError {
    fn from(e: lodestone_runner::RunnerError) -> Self {
        AppError::new("run_failed", "The Claude Code session could not start.")
            .with_details(e.to_string())
    }
}

impl From<PlanningError> for AppError {
    fn from(e: PlanningError) -> Self {
        match e {
            PlanningError::Template(t) => AppError::new("invalid", t.to_string()),
            PlanningError::Start(e) => e.into(),
            PlanningError::Run {
                status: RunExitStatus::Cancelled,
                message,
            } => AppError::new("cancelled", message),
            PlanningError::Budget(b) => AppError::new("budget", b.to_string()),
            PlanningError::Run { message, .. } => AppError::new("run_failed", message),
            PlanningError::PlanLimit { message, .. } => AppError::new("plan_limit", message),
            PlanningError::Rejected(r) => AppError::new(
                "bad_answer",
                "Claude Code answered twice, but not in a way Lodestone can use.",
            )
            .with_details(r.to_string()),
            PlanningError::Document(e) => e.into(),
            PlanningError::Store(e) => e.into(),
        }
    }
}

impl From<ChangeSetError> for AppError {
    fn from(e: ChangeSetError) -> Self {
        match e {
            ChangeSetError::Approved | ChangeSetError::NoFolder { .. } => {
                AppError::new("invalid", e.to_string())
            }
            ChangeSetError::Run(e) => e.into(),
            ChangeSetError::Store(e) => e.into(),
        }
    }
}

impl From<InboxError> for AppError {
    fn from(e: InboxError) -> Self {
        match e {
            InboxError::ReadAlready => AppError::new("invalid", e.to_string()),
            InboxError::Unusable(reasons) => AppError::new(
                "bad_answer",
                "Nothing that Claude Code proposed can be used.",
            )
            .with_details(reasons.join("\n")),
            InboxError::Run(e) => e.into(),
            InboxError::Store(e) => e.into(),
        }
    }
}

impl From<TaskError> for AppError {
    fn from(e: TaskError) -> Self {
        match e {
            TaskError::NotTrusted => AppError::new("not_trusted", e.to_string()),
            TaskError::NotReady(message) => AppError::new("invalid", message),
            TaskError::Checks(ref why) => {
                AppError::new("checks", "This project cannot be checked on this computer.")
                    .with_details(why.clone())
            }
            TaskError::Unread | TaskError::Broken => AppError::new("internal", e.to_string()),
            TaskError::Guard(e) | TaskError::Secrets(e) => {
                AppError::new("incomplete", "The guard of a session cannot be set up.")
                    .with_details(e.to_string())
            }
            TaskError::Unguarded(e) => AppError::new("unguarded", e.to_string()),
            TaskError::Git(e) => AppError::new("git", e.to_string()),
            TaskError::Run(e) => e.into(),
            TaskError::Template(e) => AppError::new("invalid", e.to_string()),
            TaskError::Document(e) => e.into(),
            TaskError::Store(e) => e.into(),
        }
    }
}

impl From<FileError> for AppError {
    fn from(e: FileError) -> Self {
        match e {
            FileError::Io { .. } => AppError::new("file", "The file could not be read or written.")
                .with_details(e.to_string()),
            other => AppError::new("invalid", other.to_string()),
        }
    }
}

impl From<DocumentError> for AppError {
    fn from(e: DocumentError) -> Self {
        match e {
            DocumentError::Changed { .. } => AppError::new("changed", e.to_string()),
            DocumentError::Store(e) => e.into(),
            DocumentError::File(FileError::Io { .. }) => {
                AppError::new("file", "Lodestone couldn't read or write a document.")
                    .with_details(e.to_string())
            }
            _ => AppError::new("invalid", e.to_string()),
        }
    }
}

impl From<LibraryError> for AppError {
    fn from(e: LibraryError) -> Self {
        match e {
            LibraryError::Changed => AppError::new("changed", e.to_string()),
            LibraryError::Secrets => AppError::new("secrets", e.to_string()),
            LibraryError::PackExists(_) => AppError::new("pack_exists", e.to_string()),
            LibraryError::File(ref cause) => {
                AppError::new("file", "Lodestone couldn't read or write a file.")
                    .with_details(cause.to_string())
            }
            LibraryError::Known(ref cause) => {
                AppError::new("storage", "Lodestone couldn't read or write its database.")
                    .with_details(cause.to_string())
            }
            LibraryError::Store(e) => e.into(),
            LibraryError::Git(GitError::Failed { ref reason, .. }) => {
                AppError::new("git", "Git could not copy that repository. Check the address, and that git can sign in there.")
                    .with_details(reason.clone())
            }
            _ => AppError::new("invalid", e.to_string()),
        }
    }
}

impl From<GitError> for AppError {
    fn from(e: GitError) -> Self {
        AppError::new("git", e.to_string())
    }
}

impl From<ApprovalError> for AppError {
    fn from(e: ApprovalError) -> Self {
        match e {
            ApprovalError::NoRoadmap => AppError::new("invalid", e.to_string()),
            ApprovalError::Changed => AppError::new("changed", e.to_string()),
            ApprovalError::Broken(r) => {
                AppError::new("invalid", "The file roadmap.json cannot be used.")
                    .with_details(r.to_string())
            }
            ApprovalError::Document(e) => e.into(),
            ApprovalError::Store(e) => e.into(),
        }
    }
}

/// Result alias for commands.
pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_errors_become_readable() {
        let e: AppError = StoreError::not_found("task", "01X").into();
        assert_eq!(e.code, "not_found");
        assert_eq!(e.message, "That task no longer exists.");
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["code"], "not_found");
        assert!(json["details"].as_str().unwrap().contains("01X"));
    }
}
