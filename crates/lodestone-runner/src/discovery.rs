//! Finding the `claude` (and other) binaries and checking their health.
//!
//! Desktop apps often start without the user's shell `PATH` (notably on
//! macOS), so besides `PATH` we search the usual install locations.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::process::{isolate_process_group, path_with_program_dir, signal_tree};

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

/// Finds `claude`. A path the user chose is the only one tried: running another program than the
/// one shown in Settings would be wrong. Without it, `PATH` and the usual install locations.
pub fn find_claude(override_path: Option<&Path>) -> Option<PathBuf> {
    match override_path {
        Some(p) => is_program(p).then(|| p.to_path_buf()),
        None => find_program("claude", &common_claude_dirs()),
    }
}

/// Whether `path` is an absolute path to a file that can be run.
pub fn is_program(path: &Path) -> bool {
    path.is_absolute() && path.is_file() && is_executable(path)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    true // Windows decides by the file's extension.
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
    if let Some(path) = path_with_program_dir(program) {
        cmd.env("PATH", path);
    }
    isolate_process_group(&mut cmd);
    let spawn_error = |source| ProbeError::Spawn {
        program: name.clone(),
        source,
    };
    let child = cmd.spawn().map_err(spawn_error)?;
    let group = child.id();
    let answer = tokio::time::timeout(Duration::from_secs(secs), child.wait_with_output()).await;
    let out = match answer {
        Ok(out) => out.map_err(spawn_error)?,
        Err(_) => {
            if let Some(pid) = group {
                signal_tree(pid, true).await;
            }
            return Err(ProbeError::Timeout {
                program: name,
                secs,
            });
        }
    };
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

    #[cfg(unix)]
    fn program(dir: &Path, text: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("claude");
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn only_the_chosen_program_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let chosen = program(dir.path(), "#!/bin/sh\n");
        assert_eq!(find_claude(Some(&chosen)), Some(chosen));
        assert_eq!(find_claude(Some(Path::new("/gone/claude"))), None);
        assert_eq!(find_claude(Some(Path::new("Cargo.toml"))), None);
        let text = dir.path().join("notes.txt");
        std::fs::write(&text, "").unwrap();
        assert_eq!(find_claude(Some(&text)), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_check_that_hangs_leaves_nothing_running() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let hangs = program(
            dir.path(),
            &format!(
                "#!/bin/bash\nsleep 60 & echo $! > {}\nwait\n",
                pid_file.display()
            ),
        );
        let err = run_capture(&hangs, &["--version"], 1).await.unwrap_err();
        assert!(matches!(err, ProbeError::Timeout { .. }));
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        let running = || {
            let kill = std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .output();
            kill.unwrap().status.success()
        };
        for _ in 0..20 {
            if !running() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("its child is still running");
    }
}
