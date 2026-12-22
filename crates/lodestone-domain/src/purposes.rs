//! What the files of a project are for: the answer of the run that is asked, and what is kept.

use serde::{Deserialize, Serialize};

/// What each of the given files is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PurposesAnswer {
    /// One entry for each file that was given.
    pub files: Vec<PurposeAnswer>,
}

/// What one file is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PurposeAnswer {
    /// The path, exactly as it was given.
    pub path: String,
    /// One line of at most 15 words: what the file is for.
    pub purpose: String,
}

/// The purpose of a file as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePurpose {
    /// The file's path in the project, with `/`.
    pub path: String,
    /// Git's name for the content it was made from.
    pub content_id: String,
    /// One line. Empty when nothing could be said about the file.
    pub purpose: String,
}
