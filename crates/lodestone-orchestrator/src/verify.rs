//! The verifier: decides from the files, the project's own commands and a review whether a task is
//! done. It never asks the session that did the work.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::verify::{Check, CheckKind, CheckStatus, Report, ReviewAnswer};
use lodestone_domain::{Project, Task};
use lodestone_git::{Change, Worktree};
use lodestone_planner::run::{Evidence, Look, Planner, PlanningError, PlanningEvent};
use lodestone_runner::AgentRunner;

use crate::commands::{run_commands, Env};
use crate::detect::{commands, CheckCommand};
use crate::pictures;
use crate::run::listed;
use crate::scope::check_scope;
use crate::stop::Stop;

/// Most characters of a patch that the reviewer gets. It can read the rest in the folder.
const MAX_PATCH: usize = 60_000;

/// Why a quick request is not checked.
const NOT_WANTED: &str = "you chose the quick way";

/// The project's commands and what they said before the task began.
#[derive(Debug, Clone, Default)]
pub struct Before {
    /// The commands. They are run after the task too, whatever it does to the files they were
    /// found in.
    pub commands: Vec<CheckCommand>,
    /// What came of those that were run.
    pub checks: Vec<Check>,
    /// The same by command.
    statuses: Vec<(CheckCommand, CheckStatus)>,
    /// What the commands find in their environment, before the task and after it.
    pub env: Env,
}

impl Before {
    /// Nothing was looked at, because the user wants no checks. Only their own setup command runs.
    pub async fn set_up_only(project: &Project, folder: &Path, env: Env, limit: Duration) -> Self {
        let line = project.settings.verify.setup.as_deref().unwrap_or_default();
        let setup = CheckCommand {
            kind: CheckKind::Install,
            line: line.trim().to_owned(),
        };
        let checks = match setup.line.is_empty() {
            true => Vec::new(),
            false => run_commands(folder, &[setup], &env, limit).await,
        };
        Self {
            checks,
            env,
            ..Self::default()
        }
    }

    /// Runs the project's commands in a worktree nobody worked in yet. When the tests are
    /// `known` to pass there, they are not run. A task may leave an old lint failure as it is, so
    /// that is always looked at.
    pub async fn look(
        project: &Project,
        folder: &Path,
        known: bool,
        env: Env,
        limit: Duration,
    ) -> Self {
        let root = Path::new(&project.root_path);
        let commands = commands(folder, &project.settings.verify, root);
        let needed = |c: &&CheckCommand| !known || c.kind != CheckKind::Test;
        let now: Vec<_> = commands.iter().filter(needed).cloned().collect();
        let checks = run_commands(folder, &now, &env, limit).await;
        let statuses = now.into_iter().zip(checks.iter().map(|c| c.status));
        Self {
            commands,
            statuses: statuses.collect(),
            checks,
            env,
        }
    }

    /// Why no attempt can be checked on this computer, if so.
    pub fn problem(&self) -> Option<&Check> {
        self.checks.iter().find(|c| {
            c.status == CheckStatus::Unavailable
                || (c.kind == CheckKind::Install && c.status == CheckStatus::Failed)
        })
    }

    /// The commands as a list, for the session that does the work.
    pub fn for_prompt(&self) -> String {
        let lines = self
            .commands
            .iter()
            .filter(|c| c.kind != CheckKind::Install);
        let lines: Vec<_> = lines
            .map(|c| {
                let note = if self.failed(c) {
                    " (fails already, before your change)"
                } else {
                    ""
                };
                format!("- `{}`{note}", c.line)
            })
            .collect();
        if lines.is_empty() {
            return "- none were found".to_owned();
        }
        lines.join("\n")
    }

    fn failed(&self, command: &CheckCommand) -> bool {
        self.had(command, CheckStatus::Failed)
    }

    fn had(&self, command: &CheckCommand, status: CheckStatus) -> bool {
        self.statuses
            .iter()
            .any(|(c, s)| c == command && *s == status)
    }

    /// Whether the command could start then: it did, or an earlier task ran it.
    fn could_start(&self, command: &CheckCommand) -> bool {
        self.commands.contains(command) && !self.had(command, CheckStatus::Skipped)
    }
}

/// What a task did, collected in its worktree.
#[derive(Debug, Clone, Copy)]
pub struct Work<'a> {
    /// The project.
    pub project: &'a Project,
    /// The task.
    pub task: &'a Task,
    /// Where it was done.
    pub tree: &'a Worktree,
    /// The files that changed.
    pub changes: &'a [Change],
    /// The same as a patch.
    pub patch: &'a str,
    /// What was agreed on with linked projects, where the task touches it.
    pub links: &'a str,
    /// What linked projects told the task.
    pub messages: &'a str,
    /// The project's rules.
    pub rules: &'a str,
}

/// Why there is no complete report.
#[derive(Debug)]
pub struct Unverified {
    /// What the other checks said, when only the review is missing.
    pub report: Option<Report>,
    /// What went wrong. It says nothing about the work.
    pub why: PlanningError,
}

impl From<PlanningError> for Unverified {
    fn from(why: PlanningError) -> Self {
        Self { report: None, why }
    }
}

/// Checks the work. The review costs tokens, so it runs only when nothing else failed. An error
/// means that the review could not be made, which says nothing about the work.
pub async fn verify<R: AgentRunner>(
    planner: &Planner<R>,
    work: Work<'_>,
    before: &Before,
    limit: Duration,
    stop: &Stop,
    mut on_event: impl FnMut(PlanningEvent) + Send,
) -> Result<Report, Unverified> {
    let scope = check_scope(&work.task.scope_paths, work.changes)
        .unwrap_or_else(|e| Check::new(CheckKind::Scope, CheckStatus::Unavailable, e.to_string()));
    let mut checks = vec![scope];
    let way = work.task.way;
    if !way.has_checks() {
        for kind in [CheckKind::Build, CheckKind::Test, CheckKind::Lint] {
            checks.push(Check::new(kind, CheckStatus::Skipped, NOT_WANTED));
        }
    } else if !work.changes.is_empty() {
        checks.extend(stop.or(run_again(work, before, limit)).await?);
    }
    let bad = |c: &Check| matches!(c.status, CheckStatus::Failed | CheckStatus::Unavailable);
    if checks.iter().any(bad) {
        let why = "waits for the other checks";
        checks.push(Check::new(CheckKind::Review, CheckStatus::Skipped, why));
        return Ok(Report {
            checks,
            criteria: Vec::new(),
        });
    }
    if way.is_quick() {
        let review = Check::new(CheckKind::Review, CheckStatus::Skipped, NOT_WANTED);
        checks.push(review);
        return Ok(Report {
            checks,
            criteria: Vec::new(),
        });
    }
    let known: Vec<String> = checks.iter().map(line).collect();
    let answer = planner
        .review(
            work.project,
            work.task,
            &work.tree.path,
            Evidence {
                links: work.links,
                messages: work.messages,
                checks: &known.join("\n"),
                change: &shortened(work.patch),
            },
            &mut on_event,
        )
        .await;
    let answer = match answer {
        Ok(answer) => answer,
        Err(why) => {
            checks.push(Check::new(
                CheckKind::Review,
                CheckStatus::Skipped,
                "was not made",
            ));
            let criteria = Vec::new();
            let report = Some(Report { checks, criteria });
            return Err(Unverified { report, why });
        }
    };
    let review = judged(&answer);
    let is_right = review.status == CheckStatus::Passed;
    checks.push(review);
    let mut report = Report {
        checks,
        criteria: answer.criteria,
    };
    if work.task.is_ui() {
        let design = match is_right {
            true => design(planner, work, &before.env, limit, stop, on_event).await,
            false => Ok(skipped_design("waits for the acceptance review")),
        };
        match design {
            Ok(check) => report.checks.push(check),
            Err(why) => {
                report.checks.push(skipped_design("was not made"));
                let report = Some(report);
                return Err(Unverified { report, why });
            }
        }
    }
    Ok(report)
}

fn skipped_design(why: &str) -> Check {
    Check::new(CheckKind::Design, CheckStatus::Skipped, why)
}

/// The second review of work that people see. It uses a strong model, so it comes last.
async fn design<R: AgentRunner>(
    planner: &Planner<R>,
    work: Work<'_>,
    env: &Env,
    limit: Duration,
    stop: &Stop,
    on_event: impl FnMut(PlanningEvent) + Send,
) -> Result<Check, PlanningError> {
    if !work.project.settings.design_review {
        return Ok(skipped_design("is turned off for this project"));
    }
    stop.check()?;
    let folder = &work.tree.path;
    let shown = pictures::take(work.project, folder, work.changes, env, limit);
    let shown = stop.or(shown).await?;
    let look = Look {
        rules: work.rules,
        scope: &listed(&work.task.scope_paths),
        change: &shortened(work.patch),
        about: &shown.about,
        pictures: &shown.taken,
    };
    let answer = planner.review_design(work.project, work.task, folder, look, on_event);
    Ok(lodestone_domain::design::judged(
        &answer.await?,
        &shown.seen,
    ))
}

/// Runs the commands from before the task, and those the task added.
async fn run_again(work: Work<'_>, before: &Before, limit: Duration) -> Vec<Check> {
    let root = Path::new(&work.project.root_path);
    let own = &work.project.settings.verify;
    let mut all = before.commands.clone();
    for command in commands(&work.tree.path, own, root) {
        if !all.contains(&command) {
            all.push(command);
        }
    }
    all.sort_by_key(|c| c.kind as u8);
    // A linter that complained already says nothing about this task.
    let (old, now): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|c| c.kind == CheckKind::Lint && before.failed(c));

    let mut checks = run_commands(&work.tree.path, &now, &before.env, limit).await;
    for (command, check) in now.iter().zip(&mut checks) {
        if check.status == CheckStatus::Unavailable && before.could_start(command) {
            check.status = CheckStatus::Failed;
            let line = &command.line;
            check.detail = format!("{line} cannot run any more. It could before this task.");
        } else if check.status == CheckStatus::Failed && before.failed(command) {
            check.detail.push_str(" It failed before this task too.");
        }
    }
    checks.extend(old.iter().map(|c| {
        let why = format!("{} failed before this task too", c.line);
        Check::new(CheckKind::Lint, CheckStatus::Skipped, why)
    }));
    for kind in [CheckKind::Build, CheckKind::Test, CheckKind::Lint] {
        if !checks.iter().any(|c| c.kind == kind) {
            let why = "no command was found for this project";
            checks.push(Check::new(kind, CheckStatus::Skipped, why));
        }
    }
    checks.sort_by_key(|c| c.kind as u8);
    checks
}

fn line(check: &Check) -> String {
    let word = match check.status {
        CheckStatus::Passed => "passed",
        CheckStatus::Failed => "failed",
        CheckStatus::Skipped => "not checked",
        CheckStatus::Unavailable => "could not run",
    };
    format!("- {}: {word} ({})", check.kind.label(), check.detail)
}

/// The patch, or its start with a note when it is very long.
fn shortened(patch: &str) -> String {
    match patch.char_indices().nth(MAX_PATCH) {
        None => patch.to_owned(),
        Some((end, _)) => format!(
            "{}\n[The change is longer. Read the files in the folder for the rest.]",
            &patch[..end]
        ),
    }
}

pub(crate) fn judged(answer: &ReviewAnswer) -> Check {
    let met = answer.criteria.iter().filter(|c| c.met).count();
    let all = answer.criteria.len();
    let status = if met == all {
        CheckStatus::Passed
    } else {
        CheckStatus::Failed
    };
    let lines = answer.criteria.iter().map(|c| {
        let word = if c.met { "met" } else { "not met" };
        format!("{}. {word}: {}", c.number, c.reason)
    });
    let detail = format!("{met} of {all} criteria met.");
    Check::new(CheckKind::Review, status, detail).with_output(lines.collect::<Vec<_>>().join("\n"))
}
