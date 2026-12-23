//! Links between the projects of a workspace.

use serde::{Deserialize, Serialize};

use crate::entities::Id;
use crate::inbox::{LinkKind, MAX_TITLE};

/// Longest contract note, in characters. It is for people and for the context of a task, so it stays short.
pub const MAX_NOTE: usize = 4_000;

/// A link as somebody wants it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LinkDraft {
    /// The project that gives something: code, an API, events or its configuration.
    pub from_id: Id,
    /// The project that uses it.
    pub to_id: Id,
    /// How.
    pub kind: LinkKind,
    /// What it is about, such as `@acme/money` or `Invoices REST v2`.
    pub title: String,
    /// The contract note: what the two agreed on. Can be empty.
    pub note: String,
    /// The tasks that touch it, of either project.
    pub task_ids: Vec<Id>,
}

impl LinkDraft {
    /// The link without spaces around its texts, or why it cannot be one.
    pub fn checked(mut self) -> Result<Self, String> {
        self.title = self.title.trim().to_owned();
        self.note = self.note.trim().to_owned();
        self.task_ids.sort();
        self.task_ids.dedup();
        if self.from_id == self.to_id {
            return Err("A project cannot depend on itself. Choose two projects.".into());
        }
        if self.title.is_empty() {
            return Err("Say what the link is about, such as the name of the API.".into());
        }
        if self.title.contains(['\n', '\r']) {
            return Err("What a link is about stands on one line.".into());
        }
        if self.title.chars().count() > MAX_TITLE {
            return Err(format!(
                "What a link is about can have at most {MAX_TITLE} characters."
            ));
        }
        if self.note.chars().count() > MAX_NOTE {
            return Err(format!(
                "A contract note can have at most {MAX_NOTE} characters."
            ));
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> LinkDraft {
        LinkDraft {
            from_id: "a".into(),
            to_id: "b".into(),
            kind: LinkKind::Api,
            title: " Invoices REST v2 ".into(),
            note: "\nPaged, 50 per page.\n".into(),
            task_ids: vec!["2".into(), "1".into(), "2".into()],
        }
    }

    #[test]
    fn a_link_is_tidied() {
        let link = draft().checked().unwrap();
        assert_eq!(link.title, "Invoices REST v2");
        assert_eq!(link.note, "Paged, 50 per page.");
        assert_eq!(link.task_ids, ["1", "2"]);
    }

    #[test]
    fn a_link_that_says_nothing_or_too_much_is_refused() {
        let refused = |change: fn(&mut LinkDraft)| {
            let mut link = draft();
            change(&mut link);
            link.checked().unwrap_err()
        };
        assert!(refused(|l| l.to_id = "a".into()).contains("itself"));
        assert!(refused(|l| l.title = " ".into()).contains("about"));
        assert!(refused(|l| l.title = "a\nb".into()).contains("one line"));
        assert!(refused(|l| l.title = "é".repeat(MAX_TITLE + 1)).contains("120"));
        assert!(refused(|l| l.note = "é".repeat(MAX_NOTE + 1)).contains("4000"));
        let mut longest = draft();
        longest.title = "é".repeat(MAX_TITLE);
        longest.note = "é".repeat(MAX_NOTE);
        assert!(longest.checked().is_ok());
    }
}
