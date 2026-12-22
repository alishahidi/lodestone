//! Whether a session still works on its task: the answer of the run that is asked.

use serde::{Deserialize, Serialize};

/// What the last steps of a session are about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WatchAnswer {
    /// True when the session still works on its task, or when that is not sure.
    pub on_task: bool,
    /// One or two short sentences: what it does instead, or why it is on its task.
    pub reason: String,
}
