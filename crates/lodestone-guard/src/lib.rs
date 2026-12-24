//! Focus guard: keeps a session of Claude Code inside its task.
//!
//! Claude Code asks `lodestone-hook` before each change and each command, and before it ends. The
//! answer comes from [`Rules`], a small file that Lodestone writes for each session.

mod bash;
mod files;
mod given;
mod hook;
mod private;
mod shell;

use std::path::{Path, PathBuf};

use lodestone_domain::library::PathRule;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub use bash::{judge, rule_for, Verdict, GIT_FORBIDDEN};
pub use hook::answer;

/// Name of the program that Claude Code calls.
pub const HOOK_PROGRAM: &str = "lodestone-hook";

/// Seconds the program may take. It needs a few milliseconds.
const HOOK_TIMEOUT: u32 = 20;

/// What to do with a command that only the user can judge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unsure {
    /// Nobody can be asked, so it does not run.
    #[default]
    Refuse,
    /// The user is asked.
    Ask,
    /// It runs: the user gave the project full autonomy.
    Allow,
}

/// What one session may do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    /// The folder it works in.
    pub folder: PathBuf,
    /// The user's own folder of the project, which nothing may change.
    pub own: PathBuf,
    /// The files it may change, as globs.
    pub scope: Vec<String>,
    /// Commands that the user blocked for the project.
    pub denylist: Vec<String>,
    /// Commands that the user always allows, letter for letter. What is forbidden stays so.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// Files in the folder that no tool may read or change: copies of the user's own, such as `.env`.
    #[serde(default)]
    pub closed: Vec<String>,
    /// What happens with commands that are neither fine nor forbidden.
    pub unsure: Unsure,
    /// Where a message to the session is left while it works.
    #[serde(default)]
    pub advice: Option<PathBuf>,
    /// Rules of the user's library for certain paths. The session is told each when it uses such a file.
    #[serde(default)]
    pub path_rules: Vec<PathRule>,
    /// Where is written down which of them it was told.
    #[serde(default)]
    pub told: Option<PathBuf>,
}

impl Rules {
    /// Reads the rules of a session.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    /// Writes the rules of a session.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // The hook must never read half of it.
        let draft = path.with_extension("draft");
        std::fs::write(&draft, serde_json::to_vec(self)?)?;
        std::fs::rename(draft, path)
    }
}

/// Leaves a message for a session that works. It reads it after its next tool, once.
pub fn advise(path: &Path, text: &str) -> std::io::Result<()> {
    // The hook must never read half of it.
    let draft = path.with_extension("draft");
    std::fs::write(&draft, text)?;
    std::fs::rename(draft, path)
}

/// The settings that make Claude Code ask `program` with the rules in `rules`. They are given to one
/// session only (`--settings`), so nothing is written into the project.
pub fn settings(program: &Path, rules: &Path) -> String {
    let hook = json!([{
        "type": "command",
        "command": program,
        "args": [rules],
        "timeout": HOOK_TIMEOUT,
        // Without this, a change goes ahead when the program cannot answer.
        "onFailure": "block",
    }]);
    // It only passes a message on, and the tool has done its work already.
    let mut after = hook.clone();
    after[0]["onFailure"] = json!("continue");
    json!({
        // A project that turns hooks off would turn these off too.
        "disableAllHooks": false,
        "hooks": {
            "PreToolUse": [{ "matcher": "Edit|MultiEdit|Write|NotebookEdit|Bash|Monitor|Read|Grep|Glob", "hooks": hook }],
            "PostToolUse": [{ "hooks": after }],
            "Stop": [{ "hooks": hook }],
            "SubagentStop": [{ "hooks": hook }],
            // What it was told is gone from its memory then.
            "SessionStart": [{ "matcher": "compact", "hooks": after }],
        },
    })
    .to_string()
}
