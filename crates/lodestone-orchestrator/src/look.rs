//! Looks whether tasks can work in a project: in a folder of its own, with the project's commands and without tokens.

use std::path::Path;
use std::time::Duration;

use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::{Id, Project, Timestamp};
use lodestone_git::{Vcs, Worktree};
use lodestone_store::now_ms;
use serde::{Deserialize, Serialize};

use crate::commands::{copy_files, environment, run_commands};
use crate::detect::commands;
use crate::run::TaskError;
use crate::schedule::Scheduler;
use crate::stop::Stop;
use crate::together::{discard, TOGETHER};

/// Most files that are named as likely missing.
const MAX_FILES: usize = 8;

/// What can be done about something that was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LookFix {
    /// Copy this file into the folder of every task.
    CopyFile {
        /// Its path in the project.
        file: String,
    },
    /// Do not copy this file any more.
    DropFile {
        /// Its path in the project.
        file: String,
    },
    /// Say in the settings which commands to run.
    Commands,
    /// Only the user can do it, outside of Lodestone.
    ByHand,
}

/// Something that is in the way of tasks, or may be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LookFinding {
    /// What it is, in a sentence or two.
    pub text: String,
    /// The end of what a command said.
    pub output: Option<String>,
    /// No task can pass before this is right. Otherwise it is only a hint.
    pub stops: bool,
    /// What helps.
    pub fix: LookFix,
}

/// What came of looking at a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectLook {
    /// What was found. Empty when all is well.
    pub findings: Vec<LookFinding>,
    /// The commands that ran, and how each ended.
    pub checks: Vec<Check>,
    /// When.
    pub looked_at: Timestamp,
}

/// Where the last look at a project is kept.
fn key(project_id: &str) -> String {
    format!("project_look/{project_id}")
}

fn finding(text: impl Into<String>, stops: bool, fix: LookFix) -> LookFinding {
    LookFinding {
        text: text.into(),
        output: None,
        stops,
        fix,
    }
}

impl Scheduler {
    /// What the last look at a project found.
    pub async fn last_look(&self, project_id: &str) -> Result<Option<ProjectLook>, TaskError> {
        Ok(self.store.get_setting(&key(project_id)).await?)
    }

    /// Whether a project is looked at now.
    pub async fn looks_at(&self, project_id: &str) -> bool {
        self.desk.lock().await.checks(project_id)
    }

    /// Stops the look at a project, and waits at most `limit` for its end. False when it goes on.
    pub async fn stop_look(&self, project_id: &str, limit: Duration) -> bool {
        let id: Id = project_id.to_owned();
        self.desk
            .lock()
            .await
            .end_checks_of(std::slice::from_ref(&id));
        self.wait_until(limit, |desk| !desk.checks(&id)).await
    }

    /// Tries the project's commands on its newest commit, in a folder that goes away again, and says what a task would
    /// miss there. Nothing in the user's own folder changes. `limit` is for each command.
    pub async fn look_at(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        project_id: &str,
        limit: Duration,
    ) -> Result<ProjectLook, TaskError> {
        let project = self.store.get_project(project_id).await?;
        if project.trusted_at.is_none() {
            return Err(TaskError::NotTrusted);
        }
        let stop = Stop::default();
        if !self.desk.lock().await.begin_check(project_id, &stop) {
            return Err(TaskError::NotReady(
                "The project is looked at already.".into(),
            ));
        }
        let home = data_dir.join(TOGETHER).join(format!("look-{project_id}"));
        let looked = stop.or(self.try_out(vcs, &project, &home, limit)).await;
        let changing = self.repository.lock().await;
        discard(vcs, std::slice::from_ref(&project), &home).await;
        drop(changing);
        self.desk.lock().await.end_check(project_id);
        let look = looked??;
        self.store.set_setting(&key(project_id), &look).await?;
        Ok(look)
    }

    async fn try_out(
        &self,
        vcs: &impl Vcs,
        project: &Project,
        home: &Path,
        limit: Duration,
    ) -> Result<ProjectLook, TaskError> {
        let root = Path::new(&project.root_path);
        let done = |findings, checks| ProjectLook {
            findings,
            checks,
            looked_at: now_ms(),
        };
        if !root.join(".git").exists() {
            let why = "This folder is no git repository of its own. Run \"git init\" in it and make a first commit, or add \
                       the whole repository as the project.";
            return Ok(done(vec![finding(why, true, LookFix::ByHand)], Vec::new()));
        }
        let changing = self.repository.lock().await;
        let tree = match vcs.head(root).await {
            Ok(head) => vcs.add_worktree(root, home, &head).await,
            Err(e) => Err(e),
        };
        drop(changing);
        let tree = match tree {
            Ok(tree) => tree,
            Err(e) => {
                let why = format!("Lodestone cannot make a folder for a task here. {e}");
                return Ok(done(vec![finding(why, true, LookFix::ByHand)], Vec::new()));
            }
        };
        let mut findings = files_left_out(vcs, project).await;
        let named = &project.settings.copied_files;
        for file in named.iter().filter(|f| !root.join(f).is_file()) {
            let text =
                format!("{file} should be copied to each task, but it is not in your folder.");
            let fix = LookFix::DropFile { file: file.clone() };
            findings.push(finding(text, true, fix));
        }
        if findings.iter().any(|f| f.stops) {
            return Ok(done(findings, Vec::new()));
        }
        if let Err(e) = copy_files(project, &tree.path).await {
            findings.insert(0, finding(e.to_string(), true, LookFix::ByHand));
            return Ok(done(findings, Vec::new()));
        }
        let lines = commands(&tree.path, &project.settings.verify, root);
        let remotes = vcs.push_addresses(root).await?;
        let env = environment(&project.settings, &tree.path, &remotes);
        let checks = run_commands(&tree.path, &lines, &env, limit).await;
        let bad = |c: &&Check| matches!(c.status, CheckStatus::Failed | CheckStatus::Unavailable);
        let mut failed: Vec<_> = checks.iter().filter(bad).map(said).collect();
        failed.append(&mut findings);
        let has_test = lines.iter().any(|c| c.kind == CheckKind::Test);
        if !has_test && project.settings.verify.test.is_none() {
            let text = "No command for tests was found, so nothing would test the work of a task. Say how your tests run, or \
                        that there are none.";
            failed.push(finding(text, false, LookFix::Commands));
        }
        Ok(done(failed, checks))
    }
}

/// What a command that failed means for tasks.
fn said(check: &Check) -> LookFinding {
    let (means, stops) = match (check.status, check.kind) {
        (CheckStatus::Unavailable, _) => ("No task can be checked on this computer.", true),
        (_, CheckKind::Install) => ("No task can start before this works.", true),
        (_, CheckKind::Build) => (
            "The project does not build as it is, so no task can pass.",
            true,
        ),
        (_, CheckKind::Test) => ("Its tests fail as it is, so no task can pass.", true),
        _ => ("It fails already. That is not held against a task.", false),
    };
    LookFinding {
        output: check.output.clone(),
        ..finding(
            format!("{} {means}", check.detail),
            stops,
            LookFix::Commands,
        )
    }
}

/// Files of the user that git ignores and that programs usually need. A task would not have them.
async fn files_left_out(vcs: &impl Vcs, project: &Project) -> Vec<LookFinding> {
    let own = Worktree {
        path: project.root_path.clone().into(),
        base: String::new(),
    };
    let ignored = match vcs.ignored(&own).await {
        Ok(ignored) => ignored,
        Err(e) => {
            tracing::warn!(error = %e, "nobody knows which files git ignores");
            return Vec::new();
        }
    };
    let named = &project.settings.copied_files;
    let missing = ignored
        .into_iter()
        .filter(|f| is_likely(f) && !named.contains(f));
    let text = |file: &str| {
        format!("{file} is in your folder, but git ignores it, so a task does not have it. Copy it when your programs need it.")
    };
    missing
        .take(MAX_FILES)
        .map(|file| finding(text(&file), false, LookFix::CopyFile { file }))
        .collect()
}

/// Whether a file is likely one with settings of this computer.
fn is_likely(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    let is_example = ["example", "sample", "template", "dist"]
        .iter()
        .any(|e| name.ends_with(e));
    let is_known = matches!(
        name.as_str(),
        "local.properties" | "appsettings.development.json" | "local_settings.py"
    );
    !name.is_empty()
        && !is_example
        && (name.starts_with(".env") || name.contains(".local.") || is_known)
}
