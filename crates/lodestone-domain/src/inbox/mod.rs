//! The Inbox: what somebody dropped, and what Lodestone proposes to make of it. Nothing of it counts
//! before the user has accepted it.

pub mod answer;
mod check;
mod place;
mod review;

use serde::{Deserialize, Serialize};

pub use check::{check_alignment, check_proposals, Checked, KnownHere};
pub use place::{edited, place, Placed};
pub use review::{acceptable, library_after, review, DropReview, ProposalLook};

use crate::entities::{Id, Timestamp};
use crate::enums::ParseEnumError;
use crate::library::ItemBody;

string_enum! {
    /// What a drop is about.
    pub enum InboxKind {
        /// Something that somebody dropped.
        Dropped => "dropped",
        /// The library itself, to bring it in line: it has no material of its own.
        Alignment => "alignment",
        /// What the user wants to change in the library, in their own words.
        Wish => "wish",
    }
}

string_enum! {
    /// How far the material of one drop is.
    pub enum InboxState {
        /// Nobody has read it yet, or reading it failed.
        Unread => "unread",
        /// There are proposals to look at.
        ToReview => "to_review",
        /// Every proposal is taken over or rejected. The material itself is gone.
        Done => "done",
    }
}

string_enum! {
    /// How sure a proposal is.
    pub enum Confidence {
        /// The material says it plainly.
        High => "high",
        /// It is likely what was meant.
        Medium => "medium",
        /// It is a guess that somebody must check.
        Low => "low",
    }
}

string_enum! {
    /// What the user decided about a proposal.
    pub enum ProposalState {
        /// Nothing yet.
        Open => "open",
        /// It goes into the library with the next "Apply".
        Accepted => "accepted",
        /// The user does not want it.
        Rejected => "rejected",
        /// It is done.
        Applied => "applied",
    }
}

string_enum! {
    /// How one project depends on another.
    pub enum LinkKind {
        /// It uses the other one's code.
        Library => "library",
        /// It calls the other one's API.
        Api => "api",
        /// It gets the other one's events.
        Events => "events",
        /// Both read the same configuration.
        SharedConfig => "shared_config",
    }
}

/// One part of what was dropped: a text, or a file that only Claude Code can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Material {
    /// The name of the file, or what stands for it. Unique in its drop.
    pub name: String,
    /// What it is.
    pub content: MaterialContent,
}

/// What a part of the material holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialContent {
    /// A text, without the secrets that can be told by their form.
    Text(String),
    /// A picture or a PDF, as it was dropped.
    File {
        /// Its type, such as `image/png`.
        media_type: String,
        /// Its bytes.
        bytes: Vec<u8>,
    },
}

/// An item that a proposal removes, because another one says the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Removal {
    /// The item.
    pub item_id: Id,
    /// The version that was read. What somebody wrote after it must not get lost.
    pub version: i64,
    /// The item that stays in its place.
    pub stays_id: Id,
    /// What that one said when it was read. It must go on saying it.
    pub stays_text: String,
}

/// Said when a drop was read and gave no proposal.
pub const NOTHING_FOUND: &str = "Claude Code found nothing here that is worth keeping.";

/// Said when a wish gave no proposal.
pub const NOTHING_WISHED: &str = "Claude Code found nothing to change for this. Say it in other words, or open the item and change it by hand. An item is deleted there too.";

/// The longest title of a proposal, in characters. It can become the name of an item.
pub const MAX_TITLE: usize = 120;

/// Something that was dropped into the Inbox of a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InboxDrop {
    /// ULID.
    pub id: Id,
    /// The workspace it was dropped into.
    pub workspace_id: Id,
    /// What it is about.
    pub kind: InboxKind,
    /// What to call it, such as the name of the file.
    pub name: String,
    /// How far it is.
    pub state: InboxState,
    /// What the user should know, such as a file that was left out.
    pub notes: Vec<String>,
    /// Why reading it failed the last time.
    pub problem: Option<String>,
    /// How many proposals there are.
    pub proposals: i64,
    /// How many of them wait for a decision.
    pub open: i64,
    /// When it was dropped.
    pub created_at: Timestamp,
    /// Last change.
    pub updated_at: Timestamp,
}

/// What a proposal adds. Changes of items that are there already are its [`ItemEdit`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "adds", rename_all = "snake_case")]
pub enum Addition {
    /// Nothing: it only changes items.
    Nothing,
    /// An item of the library. Its name is the title of the proposal.
    Item {
        /// What it says.
        body: ItemBody,
        /// The projects that use it. `None` means every one.
        projects: Option<Vec<Id>>,
    },
    /// A decision, kept with each of these projects.
    Decision {
        /// The projects it is for, at least one.
        projects: Vec<Id>,
        /// Why it was decided. Empty when the material does not say.
        why: String,
    },
    /// Work for a project, before it is planned.
    Task {
        /// The project.
        project_id: Id,
        /// What to do.
        description: String,
        /// How to see that it is done.
        done_when: Vec<String>,
    },
    /// One project depends on another.
    Link {
        /// The project that gives something: code, an API, or events.
        from_id: Id,
        /// The project that uses it.
        to_id: Id,
        /// How.
        link: LinkKind,
        /// What the two agreed on.
        note: String,
    },
}

/// Another text in the place of one that an item of the library has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ItemEdit {
    /// The item.
    pub item_id: Id,
    /// The words that are there now, exactly once. Empty to add something at the end.
    pub old: String,
    /// The words in their place. Empty to take them out.
    pub new: String,
}

/// What a proposal has in common with an item that is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Overlap {
    /// The item.
    pub item_id: Id,
    /// What both say, or where they disagree.
    pub why: String,
    /// How to bring the two together.
    pub merge: String,
}

/// What Lodestone would make of a part of the material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProposalDraft {
    /// What it is about. The name of what it adds.
    pub title: String,
    /// What it adds.
    pub adds: Addition,
    /// What it changes in the library.
    pub edits: Vec<ItemEdit>,
    /// The items that it takes out of the library, because others say the same.
    #[serde(default)]
    pub removes: Vec<Removal>,
    /// The words that it comes from.
    pub excerpt: String,
    /// The part of the material where they stand.
    pub place: String,
    /// Whether these words were found there. In a picture nobody but Claude Code has read them.
    pub is_quoted: bool,
    /// How sure it is.
    pub confidence: Confidence,
    /// What the user should check first. Empty when there is nothing.
    pub question: String,
    /// What it has in common with an item that is there.
    pub overlap: Option<Overlap>,
}

/// A proposal, with what the user decided about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Proposal {
    /// ULID.
    pub id: Id,
    /// The drop it was made from.
    pub drop_id: Id,
    /// What it says.
    pub draft: ProposalDraft,
    /// What the user decided.
    pub state: ProposalState,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last change.
    pub updated_at: Timestamp,
}
