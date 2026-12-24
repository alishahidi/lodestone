//! Runs the project's commands and says what came of each.

use std::collections::VecDeque;
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use lodestone_context::secrets::mask;
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::{Project, ProjectSettings};
use lodestone_git::{put_copies, values_of_copies, PushAddress};
use lodestone_runner::{run_shell, Hidden, ShellOutcome};

use crate::detect::CheckCommand;
use crate::run::TaskError;

/// How long one command may take.
pub const COMMAND_LIMIT: Duration = Duration::from_secs(15 * 60);

/// Names and values for the environment of a program.
pub type Env = Vec<(String, String)>;

/// Starts of the addresses of other computers. A push to one of them fails.
const REMOTES: [&str; 5] = ["https://", "http://", "ssh://", "git://", "git@"];

/// What a push goes to instead. Git knows no such address.
const NOWHERE: &str = "url.lodestone-does-not-push:";

const ENV: [(&str, &str); 3] = [
    // Test runners that would watch for changes run once.
    ("CI", "1"),
    ("NO_COLOR", "1"),
    // No compiled files next to the source.
    ("PYTHONDONTWRITEBYTECODE", "1"),
];

/// What the commands, and Claude Code when it runs them, find in their environment in this folder.
/// `remotes` are the addresses of the person's repository, which nothing may push to.
///
/// Each call gives the folder a port of its own, `LODESTONE_PORT`, and the variables of the project.
pub fn environment(settings: &ProjectSettings, folder: &Path, remotes: &[PushAddress]) -> Env {
    let mut env: Env = ENV.map(|(k, v)| (k.into(), v.into())).to_vec();
    let is_python = ["pyproject.toml", "setup.py", "setup.cfg"];
    if is_python.iter().any(|f| folder.join(f).is_file()) {
        // The person's Python environment can point to their own folder. This one comes first.
        let own = [folder.join("src"), folder.to_owned()];
        let given = std::env::var_os("PYTHONPATH").unwrap_or_default();
        let all = own.into_iter().chain(std::env::split_paths(&given));
        if let Ok(paths) = std::env::join_paths(all) {
            env.push(("PYTHONPATH".into(), paths.to_string_lossy().into_owned()));
        }
    }
    let known = REMOTES.map(|start| ("pushInsteadOf", start));
    // `pushInsteadOf` says nothing about an address that is only for pushing.
    let own = remotes.iter().map(|r| {
        let key = if r.only_push {
            "insteadOf"
        } else {
            "pushInsteadOf"
        };
        (key, r.url.as_str())
    });
    let rules: Vec<_> = known.into_iter().chain(own).collect();
    env.push(("GIT_CONFIG_COUNT".into(), rules.len().to_string()));
    for (n, (key, url)) in rules.into_iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{n}"), format!("{NOWHERE}.{key}")));
        env.push((format!("GIT_CONFIG_VALUE_{n}"), url.into()));
    }
    let port = free_port().map(|p| p.to_string()).unwrap_or_default();
    let own = settings.variables.iter();
    env.extend(own.map(|(name, value)| (name.clone(), with_port(value, &port))));
    env.push((PORT.into(), port));
    env
}

/// The variable with the port of a task.
const PORT: &str = "LODESTONE_PORT";

fn with_port(value: &str, port: &str) -> String {
    value
        .replace("${LODESTONE_PORT}", port)
        .replace("$LODESTONE_PORT", port)
}

/// A port that nobody listens on now, and that no other task was given lately.
fn free_port() -> Option<u16> {
    static GIVEN: Mutex<VecDeque<u16>> = Mutex::new(VecDeque::new());
    let mut given = GIVEN.lock().unwrap_or_else(PoisonError::into_inner);
    for _ in 0..50 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        if !given.contains(&port) {
            given.push_back(port);
            if given.len() > 200 {
                given.pop_front();
            }
            return Some(port);
        }
    }
    None
}

/// Copies the files that the user named into the folder of a task.
pub(crate) async fn copy_files(project: &Project, folder: &Path) -> Result<(), TaskError> {
    let files = &project.settings.copied_files;
    let copied = put_copies(Path::new(&project.root_path), folder, files).await;
    copied.map_err(|e| TaskError::Checks(e.to_string()))
}

/// What a program printed in this folder, without secrets that can be told and without the values of copied files.
pub(crate) fn clean(folder: &Path, output: &str) -> String {
    mask(&Hidden(values_of_copies(folder)).take_out(output))
}

/// Codes of the shell for a program that is not there or is not a program.
const NO_PROGRAM: [i32; 2] = [126, 127];

/// Runs the commands in order, each at most `limit`. After a failed install or build the rest is
/// skipped: it would fail for the same reason.
pub async fn run_commands(
    folder: &Path,
    commands: &[CheckCommand],
    env: &[(String, String)],
    limit: Duration,
) -> Vec<Check> {
    let env: Vec<_> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut checks = Vec::new();
    let mut stopped_by: Option<CheckKind> = None;
    for command in commands {
        if let Some(first) = stopped_by {
            let why = format!("{}, waits for: {}", command.line, first.label());
            checks.push(Check::new(command.kind, CheckStatus::Skipped, why));
            continue;
        }
        let check = match run_shell(folder, &command.line, &env, limit).await {
            Ok(outcome) => judge(folder, command, outcome),
            Err(e) => {
                let why = format!("{} could not be started: {e}.", command.line);
                Check::new(command.kind, CheckStatus::Unavailable, why)
            }
        };
        let needed = matches!(command.kind, CheckKind::Install | CheckKind::Build);
        if check.status == CheckStatus::Unavailable
            || (needed && check.status == CheckStatus::Failed)
        {
            stopped_by = Some(command.kind);
        }
        checks.push(check);
    }
    checks
}

fn judge(folder: &Path, command: &CheckCommand, outcome: ShellOutcome) -> Check {
    let line = &command.line;
    let took = format!("{:.1} s", outcome.took.as_secs_f64());
    let (status, detail) = match outcome.code {
        Some(0) => (CheckStatus::Passed, format!("{line}, {took}")),
        Some(code) if NO_PROGRAM.contains(&code) || misses_module(&outcome.output) => (
            CheckStatus::Unavailable,
            format!("{line} needs a program that is not installed."),
        ),
        Some(code) => (
            CheckStatus::Failed,
            format!("{line} ended with code {code} after {took}."),
        ),
        None if outcome.timed_out => (
            CheckStatus::Failed,
            format!("{line} did not finish and was stopped after {took}."),
        ),
        None => (CheckStatus::Failed, format!("{line} was stopped.")),
    };
    let output = if status == CheckStatus::Passed {
        String::new()
    } else {
        // It is kept, and goes into the next prompt.
        clean(folder, &outcome.output)
    };
    Check::new(command.kind, status, detail).with_output(output)
}

/// Python says with code 1 that a tool itself is not installed.
fn misses_module(output: &str) -> bool {
    let tools = ["pytest", "ruff"];
    let mut lines = output.lines();
    lines.any(|l| {
        tools
            .iter()
            .any(|t| l.ends_with(&format!("No module named {t}")))
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use CheckKind::*;
    use CheckStatus::*;

    async fn run(lines: &[(CheckKind, &str)], limit: Duration) -> Vec<Check> {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let commands: Vec<_> = lines
            .iter()
            .map(|(kind, line)| CheckCommand {
                kind: *kind,
                line: (*line).to_owned(),
            })
            .collect();
        run_commands(dir.path(), &commands, &[], limit).await
    }

    fn statuses(checks: &[Check]) -> Vec<CheckStatus> {
        checks.iter().map(|c| c.status).collect()
    }

    #[tokio::test]
    async fn a_failed_test_keeps_its_output_and_the_lint_still_runs() {
        let long = Duration::from_secs(20);
        let checks = run(
            &[
                (Build, "echo built"),
                (Test, "echo '1 failed'; exit 2"),
                (Lint, "true"),
            ],
            long,
        )
        .await;
        assert_eq!(statuses(&checks), [Passed, Failed, Passed]);
        assert_eq!(checks[0].output, None);
        assert_eq!(checks[1].output.as_deref(), Some("1 failed"));
        assert!(checks[1].detail.contains("code 2"), "{}", checks[1].detail);
    }

    #[tokio::test]
    async fn nothing_runs_after_a_build_that_fails() {
        let long = Duration::from_secs(20);
        let checks = run(&[(Build, "exit 1"), (Test, "true"), (Lint, "true")], long).await;
        assert_eq!(statuses(&checks), [Failed, Skipped, Skipped]);
        assert!(checks[1].detail.contains("waits for: Build"));
    }

    #[tokio::test]
    async fn a_missing_tool_is_not_a_failure_of_the_task() {
        let long = Duration::from_secs(20);
        for line in [
            "no-such-program-here test",
            "echo '/usr/bin/python3: No module named pytest' >&2; exit 1",
        ] {
            let checks = run(&[(Test, line), (Lint, "true")], long).await;
            assert_eq!(statuses(&checks), [Unavailable, Skipped], "{line}");
        }
        // The project's own missing module is one.
        let own = "echo \"ModuleNotFoundError: No module named 'rates'\"; exit 1";
        assert_eq!(statuses(&run(&[(Test, own)], long).await), [Failed]);
    }

    #[tokio::test]
    async fn a_command_that_hangs_is_stopped() {
        let checks = run(&[(Test, "sleep 60")], Duration::from_millis(200)).await;
        assert_eq!(statuses(&checks), [Failed]);
        assert!(checks[0].detail.contains("did not finish"));
    }
}
