//! Debug screen: a tiny real Claude Code run, streamed to the UI.

use lodestone_domain::PermissionMode;
use lodestone_runner::{AgentRunner, ClaudeRunner, RunOutcome, RunSpec};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::error::{AppError, AppResult};
use crate::events::spawn_output_forwarder;
use crate::state::AppState;

/// Prompt used by the hello run.
pub const HELLO_PROMPT: &str = "Reply with exactly the single word: hello";

/// Result of the debug hello run.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct DebugRunResult {
    /// Id used for the `run:output` / `run:usage` events.
    pub run_id: String,
    /// How the run ended.
    pub outcome: RunOutcome,
    /// Raw stream log on disk.
    pub log_path: String,
}

/// The id becomes a file name, so it may hold nothing that means something in a path.
fn is_run_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Runs `claude -p` with a one-word prompt on the cheapest model, read-only,
/// in a scratch folder. Streams events as `run:output` with the returned id.
#[tauri::command]
pub async fn debug_hello_run(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
) -> AppResult<DebugRunResult> {
    if !is_run_id(&run_id) {
        return Err(AppError::new("invalid", "That isn't a valid run id."));
    }
    let ticket = state
        .runs
        .reserve(&run_id)
        .ok_or_else(|| AppError::new("invalid", "That run is already in progress."))?;
    let claude = state
        .claude_path()
        .await
        .ok_or_else(AppError::claude_missing)?;
    let cwd = state.scratch_dir();
    std::fs::create_dir_all(&cwd).map_err(|e| {
        AppError::new("io", "Couldn't create the scratch folder.").with_details(e.to_string())
    })?;
    let log_path = state.scratch_log(&run_id);

    let mut spec = RunSpec::new(&cwd, HELLO_PROMPT);
    spec.model = Some("haiku".into());
    spec.max_turns = Some(1);
    spec.permission_mode = Some(PermissionMode::Plan);
    spec.log_path = Some(log_path.clone());

    tracing::info!(run_id, "debug hello run started");
    let handle = ClaudeRunner::new(claude).start(spec)?;
    ticket.started(handle.canceller.clone());
    let forward = spawn_output_forwarder(app, run_id.clone());
    let outcome = handle
        .wait_with(|ev| {
            let _ = forward.send(ev.clone());
        })
        .await;
    drop(forward);
    tracing::info!(run_id, status = %outcome.exit_status, "debug hello run ended");
    Ok(DebugRunResult {
        run_id,
        outcome,
        log_path: log_path.display().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_id_is_never_a_path() {
        assert!(is_run_id("0b9c1c3e-6a53-4d0e-9f0a-1f2e3d4c5b6a"));
        for bad in [
            "",
            "../../victim",
            "/tmp/victim",
            "a.b",
            r"c:\x",
            &"a".repeat(65),
        ] {
            assert!(!is_run_id(bad), "{bad}");
        }
    }
}
