//! What a task of one project tells a linked project.

use serde::{Deserialize, Serialize};

use crate::entities::{Id, LinkedTask, Timestamp};
use crate::enums::{ParseEnumError, TaskStatus};
use crate::text::visible;

/// Longest message, in characters. It becomes a part of what another task is told, next to others.
pub const MAX_MESSAGE: usize = 1_000;

string_enum! {
    /// How far a message is.
    pub enum MessageState {
        /// The task that wrote it is not done, so what it says is not true yet.
        Held => "held",
        /// The next task that starts is told it.
        Waiting => "waiting",
        /// A task that was told it is done.
        Read => "read",
        /// The user does not want anybody to be told it, or its task was skipped.
        Dismissed => "dismissed",
        /// Its task does not say it any more: it said something else, or its work went back.
        TakenBack => "taken_back",
    }
}

/// Something that a task of one project tells a linked project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectMessage {
    /// Entity id.
    pub id: Id,
    /// The project that it is for.
    pub to_id: Id,
    /// The task that wrote it. Its project is the one that the message is from.
    pub from: LinkedTask,
    /// The words of its session.
    pub text: String,
    /// When it was written.
    pub sent_at: Timestamp,
    /// How far it is.
    pub state: MessageState,
    /// The tasks that were told it, the first one first.
    pub readers: Vec<LinkedTask>,
    /// The tasks that the user passed it on to, and whose sessions have not read it yet.
    pub on_its_way: Vec<LinkedTask>,
}

/// What a task tells a linked project now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldProject {
    /// The name of the linked project.
    pub project: String,
    /// The words. `None` when it told something once and took it back.
    pub text: Option<String>,
}

/// A text of somebody else as a quote: no line of it can pass for a line around it.
pub fn quoted(text: &str) -> String {
    let lines = text.lines().map(|line| format!("> {line}"));
    lines.collect::<Vec<_>>().join("\n")
}

/// How far a message is that its task still says, from what happened to the tasks around it.
///
/// One that only a task was told that never finished still waits: its work is not there.
pub fn state_of(from: TaskStatus, readers: &[LinkedTask], dismissed: bool) -> MessageState {
    if readers.iter().any(|t| t.status == TaskStatus::Done) {
        MessageState::Read
    } else if dismissed || from == TaskStatus::Skipped {
        MessageState::Dismissed
    } else if from == TaskStatus::Done {
        MessageState::Waiting
    } else {
        MessageState::Held
    }
}

/// The text of a message without what nobody can see, or why it cannot be one.
pub fn message_text(text: &str) -> Result<String, String> {
    let text = visible(text).replace("\r\n", "\n");
    let text = text.replace(|c: char| c.is_control() && c != '\n', " ");
    let text = text.trim();
    if text.is_empty() {
        return Err("The message is empty.".into());
    }
    if text.chars().count() > MAX_MESSAGE {
        return Err(format!(
            "A message can have at most {MAX_MESSAGE} characters."
        ));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(status: TaskStatus) -> LinkedTask {
        LinkedTask {
            id: "t".into(),
            project_id: "p".into(),
            key: "WEB-1".into(),
            title: "Show the total".into(),
            status,
        }
    }

    #[test]
    fn a_message_waits_until_its_task_is_done_and_then_until_a_reader_is() {
        use TaskStatus::{Done, InProgress, NeedsHuman, Skipped, Verifying};
        for status in [InProgress, Verifying, NeedsHuman] {
            assert_eq!(state_of(status, &[], false), MessageState::Held);
        }
        assert_eq!(state_of(Done, &[], false), MessageState::Waiting);
        let told = [reader(InProgress), reader(NeedsHuman)];
        assert_eq!(state_of(Done, &told, false), MessageState::Waiting);
        let told = [reader(NeedsHuman), reader(Done)];
        assert_eq!(state_of(Done, &told, false), MessageState::Read);
        assert_eq!(state_of(Done, &told, true), MessageState::Read);
        assert_eq!(state_of(Done, &[], true), MessageState::Dismissed);
        assert_eq!(state_of(Skipped, &[], false), MessageState::Dismissed);
    }

    #[test]
    fn a_message_is_short_and_hides_nothing() {
        let text = message_text(" amount\u{202e} became\r\namountMinor\u{7}. ").unwrap();
        assert_eq!(text, "amount became\namountMinor .");
        assert!(message_text(" \u{200b}\n").unwrap_err().contains("empty"));
        assert!(message_text(&"é".repeat(MAX_MESSAGE)).is_ok());
        let long = message_text(&"é".repeat(MAX_MESSAGE + 1)).unwrap_err();
        assert!(long.contains("1000"), "{long}");
    }
}
