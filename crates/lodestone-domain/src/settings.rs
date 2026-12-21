//! Project settings: models per run kind, turn limits, retries, verify commands.
//!
//! Stored as JSON on the project row. Every field has a default, so settings
//! written by an older version still load.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::enums::{PermissionMode, RunKind, TaskSize};

/// Model aliases in order from cheapest to strongest. The downgrade policy
/// walks this list towards the start.
pub const MODEL_LADDER: &[&str] = &["haiku", "sonnet", "opus"];

/// Commands the verifier runs. `None` means "skip this check".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct VerifyCommands {
    /// Build command, e.g. `cargo build`.
    pub build: Option<String>,
    /// Test command, e.g. `pnpm test`.
    pub test: Option<String>,
    /// Lint command, e.g. `cargo clippy -- -D warnings`.
    pub lint: Option<String>,
}

/// Per-project settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct ProjectSettings {
    /// Model alias or id per run kind.
    pub models: BTreeMap<RunKind, String>,
    /// `--max-turns` per task size.
    pub max_turns: BTreeMap<TaskSize, u32>,
    /// Tasks run at once (1–3).
    pub concurrency: u8,
    /// Attempts before a task goes to `needs_human`.
    pub max_attempts: u32,
    /// Permission mode for execute runs.
    pub permission_mode: PermissionMode,
    /// When true, execute runs use `bypassPermissions`. Off by default.
    pub full_autonomy: bool,
    /// Tools execute runs may use without asking.
    pub allowed_tools: Vec<String>,
    /// Verifier commands.
    pub verify: VerifyCommands,
    /// Extra bash patterns the hook refuses (on top of the built-in denylist).
    pub bash_denylist: Vec<String>,
    /// Weight applied to cache-read tokens when counting usage (0.0–1.0).
    pub cache_read_weight: f64,
    /// Run the design review for `ui` tasks.
    pub design_review: bool,
    /// Take Playwright screenshots during design review (needs `dev_server`).
    pub design_screenshots: bool,
    /// Dev server command used for screenshots.
    pub dev_server: Option<String>,
    /// Claude Code settings sources to load (`--setting-sources`). Empty means all.
    pub setting_sources: Vec<String>,
    /// Tool calls between drift checks.
    pub drift_check_every: u32,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        let models = BTreeMap::from([
            (RunKind::Route, "haiku".to_owned()),
            (RunKind::Plan, "opus".to_owned()),
            (RunKind::Execute, "sonnet".to_owned()),
            (RunKind::Verify, "haiku".to_owned()),
            (RunKind::Review, "opus".to_owned()),
            (RunKind::Summarize, "haiku".to_owned()),
            (RunKind::Research, "sonnet".to_owned()),
        ]);
        let max_turns = BTreeMap::from([
            (TaskSize::Xs, 15),
            (TaskSize::S, 30),
            (TaskSize::M, 60),
            (TaskSize::L, 100),
        ]);
        Self {
            models,
            max_turns,
            concurrency: 1,
            max_attempts: 2,
            permission_mode: PermissionMode::AcceptEdits,
            full_autonomy: false,
            allowed_tools: [
                "Read",
                "Edit",
                "Write",
                "MultiEdit",
                "Glob",
                "Grep",
                "Bash",
                "TodoWrite",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            verify: VerifyCommands::default(),
            bash_denylist: Vec::new(),
            cache_read_weight: 0.1,
            design_review: true,
            design_screenshots: false,
            dev_server: None,
            setting_sources: vec!["project".to_owned(), "local".to_owned()],
            drift_check_every: 15,
        }
    }
}

impl ProjectSettings {
    /// Model for a run kind, falling back to the default table.
    pub fn model_for(&self, kind: RunKind) -> String {
        self.models
            .get(&kind)
            .cloned()
            .or_else(|| Self::default().models.get(&kind).cloned())
            .unwrap_or_else(|| "sonnet".to_owned())
    }

    /// `--max-turns` for a task size, falling back to the default table.
    pub fn max_turns_for(&self, size: TaskSize) -> u32 {
        self.max_turns
            .get(&size)
            .copied()
            .or_else(|| Self::default().max_turns.get(&size).copied())
            .unwrap_or(60)
    }

    /// Concurrency clamped to the supported range 1–3.
    pub fn effective_concurrency(&self) -> u8 {
        self.concurrency.clamp(1, 3)
    }

    /// Permission mode actually used by execute runs.
    pub fn execute_permission_mode(&self) -> PermissionMode {
        if self.full_autonomy {
            PermissionMode::BypassPermissions
        } else {
            self.permission_mode
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let s = ProjectSettings::default();
        assert_eq!(s.model_for(RunKind::Route), "haiku");
        assert_eq!(s.model_for(RunKind::Execute), "sonnet");
        assert_eq!(s.model_for(RunKind::Plan), "opus");
        assert_eq!(s.max_turns_for(TaskSize::Xs), 15);
        assert_eq!(s.max_turns_for(TaskSize::L), 100);
        assert_eq!(s.max_attempts, 2);
        assert!(!s.full_autonomy);
        assert_eq!(s.execute_permission_mode(), PermissionMode::AcceptEdits);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let s: ProjectSettings = serde_json::from_str(r#"{"concurrency": 9}"#).unwrap();
        assert_eq!(s.effective_concurrency(), 3);
        assert_eq!(s.model_for(RunKind::Summarize), "haiku");
    }

    #[test]
    fn missing_map_entry_falls_back() {
        let s: ProjectSettings = serde_json::from_str(r#"{"models": {}}"#).unwrap();
        assert_eq!(s.model_for(RunKind::Review), "opus");
    }

    #[test]
    fn full_autonomy_bypasses() {
        let s = ProjectSettings {
            full_autonomy: true,
            ..Default::default()
        };
        assert_eq!(
            s.execute_permission_mode(),
            PermissionMode::BypassPermissions
        );
    }
}
