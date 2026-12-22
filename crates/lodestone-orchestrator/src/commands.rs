//! Runs the project's commands and says what came of each.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_runner::{run_shell, ShellOutcome};

use crate::detect::CheckCommand;

/// How long one command may take.
pub const COMMAND_LIMIT: Duration = Duration::from_secs(15 * 60);

/// What the commands, and Claude Code when it runs them, find in their environment.
pub const ENV: [(&str, &str); 3] = [
    // Test runners that would watch for changes run once.
    ("CI", "1"),
    ("NO_COLOR", "1"),
    // No compiled files next to the source.
    ("PYTHONDONTWRITEBYTECODE", "1"),
];

/// Codes of the shell for a program that is not there or is not a program.
const NO_PROGRAM: [i32; 2] = [126, 127];

/// Runs the commands in order, each at most `limit`. After a failed install or build the rest is
/// skipped: it would fail for the same reason.
pub async fn run_commands(folder: &Path, commands: &[CheckCommand], limit: Duration) -> Vec<Check> {
    let mut checks = Vec::new();
    let mut stopped_by: Option<CheckKind> = None;
    for command in commands {
        if let Some(first) = stopped_by {
            let why = format!("{}, waits for: {}", command.line, first.label());
            checks.push(Check::new(command.kind, CheckStatus::Skipped, why));
            continue;
        }
        let check = match run_shell(folder, &command.line, &ENV, limit).await {
            Ok(outcome) => judge(command, outcome),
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

fn judge(command: &CheckCommand, outcome: ShellOutcome) -> Check {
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
        outcome.output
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
        run_commands(dir.path(), &commands, limit).await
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
