//! What Claude Code answers when it has read something from the Inbox.
//!
//! The JSON Schema is made from these types, and the doc comments become the descriptions the model
//! reads. The rules that a schema cannot express are in [`check_proposals`](super::check_proposals).

use serde::{Deserialize, Serialize};

use super::{Confidence, LinkKind};

/// What is worth keeping of the material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProposalsAnswer {
    /// One entry for each thing worth keeping, in the order of the material. Empty when there is nothing.
    pub proposals: Vec<ProposalAnswer>,
}

/// One thing worth keeping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProposalAnswer {
    /// Short name on one line, such as `Money and rounding`. It becomes the name of what is added.
    pub title: String,
    /// What is new.
    pub adds: AddsAnswer,
    /// Changes in items of the library. Empty when nothing there changes.
    pub edits: Vec<EditAnswer>,
    /// The words of the material that this comes from, copied exactly, without `...` in the middle.
    pub excerpt: String,
    /// The name of the part of the material where they stand, exactly as it is given.
    pub part: String,
    /// `high` when the material says it plainly, `medium` when it is likely, `low` when it is a guess.
    pub confidence: Confidence,
    /// What the user should check before accepting. Empty when nothing is unclear.
    pub question: String,
    /// The item of the library that says something about the same, or that disagrees. `null` when there is
    /// none.
    pub overlap: Option<OverlapAnswer>,
}

/// What a proposal adds. An empty list of projects means every project of the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AddsAnswer {
    /// Nothing new: the edits are all.
    Nothing,
    /// What agents must or must not do.
    Rule {
        /// Globs of the files it is for, such as `src/**/*.java`. Empty for every file.
        paths: Vec<String>,
        /// The rule in Markdown, short and exact.
        text: String,
        /// Names of the projects that use it.
        projects: Vec<String>,
    },
    /// An agent that a session can hand work to.
    Agent {
        /// When to use it, in one sentence.
        description: String,
        /// Its prompt.
        text: String,
        /// Names of the projects that use it.
        projects: Vec<String>,
    },
    /// How to do a certain kind of work, step by step. A session loads it when it needs it.
    Skill {
        /// When to use it, in one sentence.
        description: String,
        /// The steps in Markdown.
        text: String,
        /// Names of the projects that use it.
        projects: Vec<String>,
    },
    /// A program that must run each time something happens in a session.
    Hook {
        /// An event of Claude Code, such as `Stop`, `PostToolUse` or `PreToolUse`.
        event: String,
        /// The tools it is for, such as `Edit|Write`. Empty for all, and for events without a tool.
        matcher: String,
        /// The command line. Only what the material names, or a usual command of the project.
        command: String,
        /// Names of the projects that use it.
        projects: Vec<String>,
    },
    /// A prompt that the user starts by its name.
    Command {
        /// What it does, in one sentence.
        description: String,
        /// The prompt.
        text: String,
        /// Names of the projects that use it.
        projects: Vec<String>,
    },
    /// Knowledge to look up, such as a glossary or how a system works.
    Document {
        /// The file it becomes in a project, such as `docs/glossary.md`.
        path: String,
        /// The document in Markdown.
        text: String,
        /// Names of the projects that use it.
        projects: Vec<String>,
    },
    /// Something that was decided, and that is no rule for the daily work.
    Decision {
        /// Why. Empty when the material does not say.
        why: String,
        /// Names of the projects it is about. At least one.
        projects: Vec<String>,
    },
    /// Work that somebody must do once.
    Task {
        /// Name of the project.
        project: String,
        /// What to do, for somebody who has not read the material. With the date, when there is one.
        description: String,
        /// How to see that it is done, one line each.
        done_when: Vec<String>,
    },
    /// One project depends on another.
    Link {
        /// Name of the project that gives the code, the API or the events.
        from: String,
        /// Name of the project that uses them.
        to: String,
        /// How they depend on each other.
        link: LinkKind,
        /// What the two agreed on, in one or two sentences.
        note: String,
    },
}

/// Other words in the place of some that an item has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct EditAnswer {
    /// The number of the item, such as `L3`.
    pub item: String,
    /// Words of its text, copied exactly. They must stand there only once. Empty to add at the end.
    pub old: String,
    /// The words in their place. Empty to take them out.
    pub new: String,
}

/// An item that says something about the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OverlapAnswer {
    /// The number of the item, such as `L3`.
    pub item: String,
    /// What both say, or where they disagree, in one sentence.
    pub why: String,
    /// How this proposal brings them together, in one sentence.
    pub merge: String,
}

/// What would make the library shorter, clearer and free of contradictions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AlignmentAnswer {
    /// One entry for each change that makes sense alone, the most important one first. Empty when the library is
    /// fine as it is.
    pub proposals: Vec<AlignAnswer>,
}

/// One change of the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AlignAnswer {
    /// What it does, short and on one line, such as `Merge the two rules about money`.
    pub title: String,
    /// The changes in the texts of items. Empty when an item only goes.
    pub edits: Vec<EditAnswer>,
    /// The numbers of the items that go, such as `L5`, because the item in `overlap` says it all after the edits.
    /// Empty when all of them stay.
    pub removes: Vec<String>,
    /// Words of an item that show why, copied exactly, without `...` in the middle.
    pub excerpt: String,
    /// The number of the item where they stand.
    pub item: String,
    /// `high` when nothing gets lost, `medium` when it is likely, `low` when somebody must decide.
    pub confidence: Confidence,
    /// What the user should check before accepting. Empty when nothing is unclear.
    pub question: String,
    /// The item that stays, and what it has in common with the others. `null` when only one item is about it.
    pub overlap: Option<OverlapAnswer>,
}
