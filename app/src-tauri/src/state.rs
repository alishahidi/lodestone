//! Shared application state managed by Tauri.

use std::path::{Path, PathBuf};

use lodestone_orchestrator::own::OwnSessions;
use lodestone_orchestrator::proof::Proof;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::discovery::find_claude;
use lodestone_store::Store;

use crate::active_runs::ActiveRuns;
use crate::looks::Looks;
use crate::merges::Merges;

/// App-settings key for a user-chosen `claude` path.
pub const CLAUDE_PATH_KEY: &str = "claude_path";

/// State available to every command.
#[derive(Debug)]
pub struct AppState {
    /// The database.
    pub store: Store,
    /// The OS app-data directory (database, logs, backups).
    pub data_dir: PathBuf,
    /// Planning runs and other single runs in progress.
    pub runs: ActiveRuns,
    /// The work on the tasks of every project.
    pub work: Scheduler,
    /// Which Claude Code was seen asking the guard.
    pub proof: Proof,
    /// Sources for the library that the user looks at.
    pub looks: Looks,
    /// Which finished plans the user has merged.
    pub merges: Merges,
    /// The sessions that the user started with `lodestone claude`.
    pub own: OwnSessions,
}

impl AppState {
    /// Creates the state.
    pub fn new(store: Store, data_dir: PathBuf) -> Self {
        Self {
            work: Scheduler::new(store.clone()),
            store,
            data_dir,
            runs: ActiveRuns::default(),
            proof: Proof::default(),
            looks: Looks::default(),
            merges: Merges::default(),
            own: OwnSessions::default(),
        }
    }

    /// The user's `claude` path override, if set.
    pub async fn claude_override(&self) -> Option<PathBuf> {
        self.store
            .get_setting::<String>(CLAUDE_PATH_KEY)
            .await
            .ok()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
    }

    /// Resolves the `claude` binary: the path the user chose, or else PATH and common locations.
    pub async fn claude_path(&self) -> Option<PathBuf> {
        let o = self.claude_override().await;
        find_claude(o.as_deref())
    }

    /// Directory for scratch runs that don't belong to a project.
    pub fn scratch_dir(&self) -> PathBuf {
        self.data_dir.join("scratch")
    }

    /// Directory for raw run logs of scratch runs.
    pub fn scratch_log(&self, run_id: &str) -> PathBuf {
        self.data_dir.join("runs").join(format!("{run_id}.jsonl"))
    }

    /// The data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}
