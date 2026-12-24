//! `health_check` and the `claude` path setting.

use std::path::{Path, PathBuf};

use lodestone_orchestrator::guard::Programs;
use lodestone_runner::discovery::{
    claude_auth_status, find_git, is_program, program_version, AuthStatus,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::{AppState, CLAUDE_PATH_KEY};

/// Oldest Claude Code version Lodestone is tested with.
pub const MIN_CLAUDE_VERSION: &str = "2.1.0";

/// Status of one external tool.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ToolHealth {
    /// Found on this machine.
    pub found: bool,
    /// Absolute path, when found.
    pub path: Option<String>,
    /// Version, when it could be read.
    pub version: Option<String>,
    /// Problem description, when something is wrong.
    pub problem: Option<String>,
}

/// Result of the requirements check.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct HealthReport {
    /// Claude Code.
    pub claude: ToolHealth,
    /// Claude Code sign-in.
    pub claude_auth: Option<AuthStatus>,
    /// git.
    pub git: ToolHealth,
    /// The path override the user set, if any.
    pub claude_override: Option<String>,
    /// True when everything needed to run is in place.
    pub ready: bool,
    /// The OS, for showing the right install steps (`linux`, `macos`, `windows`).
    pub os: String,
}

/// Compares dotted versions numerically (`2.10.0` > `2.9.1`).
pub fn version_at_least(version: &str, min: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.split('.')
            .map(|p| {
                p.chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
            })
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parse(version) >= parse(min)
}

/// Checks Claude Code: found, starts, new enough, signed in.
async fn check_claude(
    path: Option<PathBuf>,
    chosen: Option<&Path>,
) -> (ToolHealth, Option<AuthStatus>) {
    let mut health = ToolHealth {
        found: path.is_some(),
        path: path.as_ref().map(|p| p.display().to_string()),
        version: None,
        problem: None,
    };
    let Some(path) = path else {
        health.problem = Some(match chosen {
            Some(p) => format!("No program at {}. Check the path or clear it.", p.display()),
            None => "Claude Code was not found on this computer.".into(),
        });
        return (health, None);
    };
    // Together, so a slow start is waited for once.
    let (version, auth) = tokio::join!(program_version(&path), claude_auth_status(&path));
    match version {
        Ok(v) => {
            if !version_at_least(&v, MIN_CLAUDE_VERSION) {
                health.problem = Some(format!(
                    "Claude Code {v} is older than {MIN_CLAUDE_VERSION}. Update it with `claude update`."
                ));
            }
            health.version = Some(v);
        }
        Err(e) => health.problem = Some(format!("Claude Code didn't start: {e}")),
    }
    if let Err(e) = &auth {
        tracing::warn!(error = %e, "claude auth status failed");
        if health.problem.is_none() {
            health.problem = Some("Couldn't check the Claude Code sign-in.".into());
        }
    }
    // Not being signed in is reported in `claude_auth`, not as a problem of the program.
    (health, auth.ok())
}

/// Checks git: found and starts.
async fn check_git() -> ToolHealth {
    let Some(path) = find_git() else {
        return ToolHealth {
            found: false,
            path: None,
            version: None,
            problem: Some("git was not found on this computer.".into()),
        };
    };
    let version = program_version(&path).await;
    ToolHealth {
        found: true,
        path: Some(path.display().to_string()),
        problem: version
            .as_ref()
            .err()
            .map(|e| format!("git didn't start: {e}")),
        version: version.ok(),
    }
}

/// Checks Claude Code (installed, version, signed in) and git.
#[tauri::command]
pub async fn health_check(state: State<'_, AppState>) -> AppResult<HealthReport> {
    let claude_override = state.claude_override().await;
    let path = state.claude_path().await;
    let ((claude, claude_auth), git) =
        tokio::join!(check_claude(path, claude_override.as_deref()), check_git());
    let ready = claude.found
        && claude.problem.is_none()
        && claude_auth.as_ref().is_some_and(|a| a.logged_in)
        && git.found
        && git.problem.is_none();
    Ok(HealthReport {
        claude,
        claude_auth,
        git,
        claude_override: claude_override.map(|p| p.display().to_string()),
        ready,
        os: std::env::consts::OS.to_owned(),
    })
}

/// Says why no session can start with this Claude Code, if so: each is tried out once, without tokens. `None` when it
/// asks the guard, or when there is none.
#[tauri::command]
pub async fn guard_check(state: State<'_, AppState>) -> AppResult<Option<String>> {
    let Some(claude) = state.claude_path().await else {
        return Ok(None);
    };
    let programs = match Programs::find() {
        Ok(programs) => programs,
        Err(why) => return Ok(Some(why)),
    };
    let seen = state.proof.require(&claude, &programs).await;
    Ok(seen.err().map(|e| e.to_string()))
}

/// Sets (or clears, with `null` or empty) the `claude` path override.
#[tauri::command]
pub async fn settings_set_claude_path(
    state: State<'_, AppState>,
    path: Option<String>,
) -> AppResult<()> {
    let value = path.map(|p| p.trim().to_owned()).unwrap_or_default();
    if !value.is_empty() && !is_program(Path::new(&value)) {
        return Err(AppError::new(
            "invalid",
            "That isn't a program. Enter the full path to the claude program itself.",
        ));
    }
    state.store.set_setting(CLAUDE_PATH_KEY, &value).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(version_at_least("2.1.353", "2.1.0"));
        assert!(version_at_least("2.10.0", "2.9.9"));
        assert!(!version_at_least("1.9.0", "2.1.0"));
        assert!(version_at_least("2.1.0", "2.1.0"));
    }
}
