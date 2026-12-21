//! `health_check` and the `claude` path setting.

use lodestone_runner::discovery::{claude_auth_status, find_git, program_version, AuthStatus};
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

/// Checks Claude Code (installed, version, signed in) and git.
#[tauri::command]
pub async fn health_check(state: State<'_, AppState>) -> AppResult<HealthReport> {
    let claude_override = state.claude_override().await;
    let mut claude = ToolHealth {
        found: false,
        path: None,
        version: None,
        problem: None,
    };
    let mut claude_auth = None;
    match state.claude_path().await {
        None => {
            claude.problem = Some(match &claude_override {
                Some(p) => format!("No program at {}. Check the path or clear it.", p.display()),
                None => "Claude Code was not found on this computer.".into(),
            });
        }
        Some(path) => {
            claude.found = true;
            claude.path = Some(path.display().to_string());
            match program_version(&path).await {
                Ok(v) => {
                    if !version_at_least(&v, MIN_CLAUDE_VERSION) {
                        claude.problem = Some(format!(
                            "Claude Code {v} is older than {MIN_CLAUDE_VERSION}. Update it with `claude update`."
                        ));
                    }
                    claude.version = Some(v);
                }
                Err(e) => claude.problem = Some(format!("Claude Code didn't start: {e}")),
            }
            match claude_auth_status(&path).await {
                Ok(a) => {
                    if !a.logged_in && claude.problem.is_none() {
                        claude.problem = Some(
                            "Claude Code isn't signed in. Run `claude` in a terminal and sign in."
                                .into(),
                        );
                    }
                    claude_auth = Some(a);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "claude auth status failed");
                    if claude.problem.is_none() {
                        claude.problem = Some("Couldn't check the Claude Code sign-in.".into());
                    }
                }
            }
        }
    }

    let git = match find_git() {
        None => ToolHealth {
            found: false,
            path: None,
            version: None,
            problem: Some("git was not found on this computer.".into()),
        },
        Some(path) => {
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
    };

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

/// Sets (or clears, with `null` or empty) the `claude` path override.
#[tauri::command]
pub async fn settings_set_claude_path(
    state: State<'_, AppState>,
    path: Option<String>,
) -> AppResult<()> {
    let value = path.map(|p| p.trim().to_owned()).unwrap_or_default();
    if !value.is_empty() && !std::path::Path::new(&value).is_file() {
        return Err(AppError::new(
            "invalid",
            "That path isn't a file. Choose the claude program itself.",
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
