//! Finding the `claude` (and other) binaries and checking their health.
//!
//! Desktop apps often start without the user's shell `PATH` (notably on
//! macOS), so besides `PATH` we search the usual install locations.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

/// Sign-in status reported by `claude auth status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AuthStatus {
    /// True when signed in.
    pub logged_in: bool,
    /// `claude.ai`, `api_key`, ...
    pub auth_method: Option<String>,
    /// Plan type, when reported.
    pub subscription_type: Option<String>,
}

/// Errors from probing a binary.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// The process could not start.
    #[error("could not run {program}: {source}")]
    Spawn {
        /// Program path.
        program: String,
        /// Underlying error.
        source: std::io::Error,
    },
    /// It took too long.
    #[error("{program} did not answer within {secs} seconds")]
    Timeout {
        /// Program path.
        program: String,
        /// Timeout.
        secs: u64,
    },
    /// It ran but the output was not understood.
    #[error("unexpected output from {program}: {detail}")]
    BadOutput {
        /// Program path.
        program: String,
        /// What was wrong.
        detail: String,
    },
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// File names a program can have on this OS.
fn candidate_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
            name.to_owned(),
        ]
    } else {
        vec![name.to_owned()]
    }
}

/// Extra directories where `claude` is commonly installed.
pub fn common_claude_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".claude").join("local"));
        dirs.push(home.join(".npm-global").join("bin"));
        dirs.push(home.join(".bun").join("bin"));
        dirs.push(home.join(".volta").join("bin"));
        // nvm installs: ~/.nvm/versions/node/<version>/bin
        if let Ok(entries) = std::fs::read_dir(home.join(".nvm").join("versions").join("node")) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path().join("bin"))
                .collect();
            versions.sort();
            versions.reverse();
            dirs.extend(versions);
        }
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Programs").join("claude"));
        }
    } else {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
    }
    dirs
}

/// Finds `name` on `PATH`, then in `extra_dirs`.
pub fn find_program(name: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let names = candidate_names(name);
    path_dirs
        .iter()
        .chain(extra_dirs)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Finds `claude`: the user's override first (if it exists), then `PATH`,
/// then common install locations.
pub fn find_claude(override_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = override_path {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    find_program("claude", &common_claude_dirs())
}

/// Finds `git`.
pub fn find_git() -> Option<PathBuf> {
    let extra = if cfg!(windows) {
        vec![
            PathBuf::from(r"C:\Program Files\Git\cmd"),
            PathBuf::from(r"C:\Program Files (x86)\Git\cmd"),
        ]
    } else {
        vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
        ]
    };
    find_program("git", &extra)
}

async fn run_capture(program: &Path, args: &[&str], secs: u64) -> Result<String, ProbeError> {
    let name = program.display().to_string();
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let fut = cmd.output();
    let out = tokio::time::timeout(Duration::from_secs(secs), fut)
        .await
        .map_err(|_| ProbeError::Timeout {
            program: name.clone(),
            secs,
        })?
        .map_err(|source| ProbeError::Spawn {
            program: name.clone(),
            source,
        })?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() && stdout.trim().is_empty() {
        return Err(ProbeError::BadOutput {
            program: name,
            detail: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }
    Ok(stdout)
}

/// Runs `<program> --version` and returns the first version-looking token.
pub async fn program_version(program: &Path) -> Result<String, ProbeError> {
    let out = run_capture(program, &["--version"], 15).await?;
    parse_version(&out).ok_or_else(|| ProbeError::BadOutput {
        program: program.display().to_string(),
        detail: out.trim().to_owned(),
    })
}

/// Extracts `1.2.3` from text like `2.1.353 (Claude Code)` or `git version 2.53.0`.
pub fn parse_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.'))
        .find(|t| {
            t.split('.').count() >= 2
                && t.split('.')
                    .next()
                    .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        })
        .map(str::to_owned)
}

/// Runs `claude auth status` (no tokens spent) and parses the JSON answer.
pub async fn claude_auth_status(program: &Path) -> Result<AuthStatus, ProbeError> {
    let out = run_capture(program, &["auth", "status"], 20).await?;
    parse_auth_status(&out).ok_or_else(|| ProbeError::BadOutput {
        program: program.display().to_string(),
        detail: "auth status was not JSON".into(),
    })
}

/// Parses `claude auth status` JSON. Only non-identifying fields are kept.
pub fn parse_auth_status(text: &str) -> Option<AuthStatus> {
    let v: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    Some(AuthStatus {
        logged_in: v.get("loggedIn")?.as_bool()?,
        auth_method: v
            .get("authMethod")
            .and_then(|x| x.as_str())
            .map(str::to_owned),
        subscription_type: v
            .get("subscriptionType")
            .and_then(|x| x.as_str())
            .map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(
            parse_version("2.1.353 (Claude Code)\n").as_deref(),
            Some("2.1.353")
        );
        assert_eq!(
            parse_version("git version 2.53.0").as_deref(),
            Some("2.53.0")
        );
        assert_eq!(parse_version("no version here"), None);
    }

    #[test]
    fn auth_status_keeps_only_safe_fields() {
        let s = parse_auth_status(
            r#"{"loggedIn":true,"authMethod":"claude.ai","email":"x@y.z","subscriptionType":"team"}"#,
        )
        .unwrap();
        assert_eq!(
            s,
            AuthStatus {
                logged_in: true,
                auth_method: Some("claude.ai".into()),
                subscription_type: Some("team".into())
            }
        );
        assert!(parse_auth_status("Not logged in").is_none());
    }

    #[test]
    fn override_must_exist() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("claude");
        std::fs::write(&fake, "").unwrap();
        assert_eq!(find_claude(Some(&fake)), Some(fake));
    }
}
