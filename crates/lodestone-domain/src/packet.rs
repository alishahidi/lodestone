//! The context packet: exactly what a session of Claude Code was told, and what it is made of.

use serde::{Deserialize, Serialize};

/// What a part of a packet is. The parts come in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// The project's rules.
    Rules,
    /// The project's architecture.
    Architecture,
    /// The task, its criteria and its paths.
    Task,
    /// What the tasks it depends on did.
    Dependencies,
    /// What research found out: for this task, and what else is there to read.
    Research,
    /// What was agreed on with linked projects, where the task touches it.
    Links,
    /// What tasks of linked projects told this one.
    Messages,
    /// The project's files, and what is in the closest ones.
    Map,
    /// What was wrong with the attempt before.
    Problems,
    /// Everything else: how to work, and the commands that check it.
    Instructions,
}

/// One part of a packet, for people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PacketPart {
    /// What it is.
    pub kind: PartKind,
    /// About how many tokens it has.
    pub tokens: usize,
    /// Where it comes from, in a few words. Empty when there is nothing to add.
    pub note: String,
}

/// What a session was told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Packet {
    /// The whole prompt.
    pub prompt: String,
    /// What it is made of. Together the parts have the size of the prompt.
    pub parts: Vec<PacketPart>,
}
