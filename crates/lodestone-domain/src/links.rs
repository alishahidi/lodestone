//! Links between the projects of a workspace.

use serde::{Deserialize, Serialize};

use crate::entities::{Id, Timestamp};
use crate::inbox::{Confidence, LinkKind, MAX_TITLE};
use crate::text::one_line;
use crate::walk::FitState;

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

/// One use of the other project behind a link. It never holds a value of a setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LinkCall {
    /// What is used: a route, a package, an event, a file or a setting.
    pub name: String,
    /// Where it is used: a file with its line.
    pub place: String,
    /// Where the other project has it, or had it before it was gone.
    pub there: Option<String>,
    /// Whether it fits. "Missing" is only said of what was there before.
    pub state: FitState,
    /// The same as a sentence for the user.
    pub words: String,
}

impl LinkCall {
    /// The use with texts that can be shown: names in files can be a stranger's.
    pub fn plain(self) -> Self {
        Self {
            name: one_line(&self.name, MAX_TITLE),
            place: one_line(&self.place, MAX_WHY),
            there: self.there.map(|there| one_line(&there, MAX_WHY)),
            words: one_line(&self.words, MAX_WHY),
            ..self
        }
    }
}

/// What stands behind one link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LinkCalls {
    /// The link.
    pub link_id: Id,
    /// Every use, what does not fit first.
    pub calls: Vec<LinkCall>,
    /// When the files were read.
    pub looked_at: Timestamp,
}

/// Why a contract note cannot be kept, when it is too long.
pub fn check_note(note: &str) -> Result<(), String> {
    if note.trim().chars().count() > MAX_NOTE {
        return Err(format!(
            "A contract note can have at most {MAX_NOTE} characters."
        ));
    }
    Ok(())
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
        check_note(&self.note)?;
        Ok(self)
    }
}

/// A link in words, as a sentence about the project that gives something and the one that uses it.
pub fn in_words(kind: LinkKind, from: &str, to: &str) -> String {
    match kind {
        LinkKind::Library => format!("{to} uses code of {from}"),
        LinkKind::Api => format!("{to} calls the API of {from}"),
        LinkKind::Events => format!("{to} gets events from {from}"),
        LinkKind::SharedConfig => format!("{to} reads the configuration of {from}"),
    }
}

/// How a linked project depends on this one, or the other way round, as the end of a sentence about it. `uses_this` is
/// true when the linked project is the one that uses something.
pub fn seen_from_here(kind: LinkKind, uses_this: bool) -> &'static str {
    match (kind, uses_this) {
        (LinkKind::Library, true) => "uses the code of this project",
        (LinkKind::Library, false) => "gives this project its code",
        (LinkKind::Api, true) => "calls the API of this project",
        (LinkKind::Api, false) => "has the API that this project calls",
        (LinkKind::Events, true) => "gets the events of this project",
        (LinkKind::Events, false) => "sends events to this project",
        (LinkKind::SharedConfig, _) => "shares configuration with this project",
    }
}

/// Longest reason of a link that was found, in characters.
const MAX_WHY: usize = 300;

/// A link that the files of the projects speak for. Nobody said yet that it is true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundDraft {
    /// The project that gives something.
    pub from_id: Id,
    /// The project that uses it.
    pub to_id: Id,
    /// How.
    pub kind: LinkKind,
    /// What stays the same when it is found again, although the title can change. Empty when there is only one of
    /// its kind between the two.
    pub key: String,
    /// What it is about.
    pub title: String,
    /// What speaks for it, as a sentence for the user.
    pub why: String,
    /// How sure it is.
    pub confidence: Confidence,
}

impl FoundDraft {
    /// The draft with texts that can be shown: names in files can be a stranger's.
    pub fn plain(self) -> Self {
        Self {
            key: one_line(&self.key, MAX_TITLE),
            title: one_line(&self.title, MAX_TITLE),
            why: one_line(&self.why, MAX_WHY),
            ..self
        }
    }

    /// Whether the user has this link already, perhaps in other words.
    pub fn is_covered_by(&self, kind: LinkKind, from_id: &str, to_id: &str, title: &str) -> bool {
        self.kind == kind
            && self.from_id == from_id
            && self.to_id == to_id
            && names(&title.to_lowercase(), &self.key.to_lowercase())
    }
}

/// Whether a text has a name in it, and not only a longer one: `@acme/ui-icons` is not `@acme/ui`.
fn names(text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || "-_/@".contains(c);
    name.is_empty()
        || text.match_indices(name).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let mut after = text[at + name.len()..].chars();
            let goes_on = match after.next() {
                // The end of a sentence, or the next part of a name.
                Some('.') => after.next().is_some_and(is_part),
                next => next.is_some_and(is_part),
            };
            !goes_on && !before.is_some_and(|c| is_part(c) || c == '.')
        })
}

/// A link that was found and that the user has not decided about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FoundLink {
    /// ULID.
    pub id: Id,
    /// The project that gives something.
    pub from_id: Id,
    /// The project that uses it.
    pub to_id: Id,
    /// How.
    pub kind: LinkKind,
    /// What it is about.
    pub title: String,
    /// What speaks for it, as a sentence for the user.
    pub why: String,
    /// How sure it is.
    pub confidence: Confidence,
    /// When it was found first.
    pub created_at: Timestamp,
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
    fn a_link_in_words_is_about_who_uses_it() {
        let words = LinkKind::ALL
            .iter()
            .map(|kind| in_words(*kind, "billing-api", "web-app"));
        assert!(words
            .clone()
            .all(|w| w.starts_with("web-app ") && w.ends_with(" billing-api")));
        assert_eq!(
            words.collect::<std::collections::HashSet<_>>().len(),
            LinkKind::ALL.len()
        );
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
