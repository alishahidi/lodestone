//! Checks all projects of a change set together: their folders side by side, each with its change, and the contract tests
//! that they have.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lodestone_domain::changes::together::{Commits, Together, TogetherPart};
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::{ChangeSet, Project};
use lodestone_git::{Vcs, Worktree};
use lodestone_store::now_ms;

use crate::commands::{environment, run_commands, Env};
use crate::detect::{commands, contract, CheckCommand};
use crate::run::TaskError;
use crate::schedule::Scheduler;
use crate::stop::Stop;

/// A project in its folder beside the others.
struct Place {
    project: Project,
    tree: Worktree,
    /// What installs and builds it.
    builds: Vec<CheckCommand>,
    contract: Option<CheckCommand>,
    env: Env,
}

impl Scheduler {
    /// Checks the projects of a change set together once all of its tasks are over, and keeps what came of it. Nothing in
    /// the user's own folders changes. `limit` is for each command. `on_change` hears when it has begun and when it has
    /// ended.
    pub async fn check_together(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        change_id: &str,
        limit: Duration,
        on_change: impl Fn(),
    ) -> Result<Together, TaskError> {
        let refuse = |why: &str| Err(TaskError::NotReady(why.into()));
        let stop = Stop::default();
        {
            let mut desk = self.desk.lock().await;
            let change = self.store.get_change_set(change_id).await?;
            let tasks: Vec<_> = change
                .parts
                .iter()
                .filter_map(|p| p.task.as_ref())
                .collect();
            if tasks.is_empty() || !tasks.iter().all(|t| t.status.is_terminal()) {
                return refuse("The projects are checked together when all of the tasks are over.");
            }
            for task in &tasks {
                let project = self.store.get_project(&task.project_id).await?;
                if project.trusted_at.is_none() {
                    return Err(TaskError::NotTrusted);
                }
            }
            if !desk.begin_check(change_id, &stop) {
                return refuse("The projects are checked together already.");
            }
        }
        on_change();
        let made = self.look_together(vcs, data_dir, change_id, limit, &stop);
        let made = made.await;
        self.desk.lock().await.end_check(change_id);
        on_change();
        made
    }

    /// The same, when a task was the last of its change set that was open, and only once for the same commits. False when
    /// there is nothing to do.
    pub async fn check_when_over(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        task_id: &str,
        limit: Duration,
        on_change: impl Fn(),
    ) -> Result<bool, TaskError> {
        let Some(change_id) = self.store.change_of_task(task_id).await? else {
            return Ok(false);
        };
        let change = self.store.get_change_set(&change_id).await?;
        let is_over = |c: &ChangeSet| {
            let mut tasks = c.parts.iter().filter_map(|p| p.task.as_ref());
            tasks.all(|t| t.status.is_terminal())
        };
        let commits = self.store.change_commits(&change_id).await?;
        let has_change = commits.iter().any(|(_, commit)| commit.is_some());
        if change.started_at.is_none() || !is_over(&change) || !has_change || commits.len() < 2 {
            return Ok(false);
        }
        let last = self.store.get_together(&change_id).await?;
        if last.is_some_and(|l| l.is_for(&commits)) || self.checks_together(&change_id).await {
            return Ok(false);
        }
        self.check_together(vcs, data_dir, &change_id, limit, on_change)
            .await?;
        Ok(true)
    }

    /// Whether the projects of a change set are checked together now.
    pub async fn checks_together(&self, change_id: &str) -> bool {
        self.desk.lock().await.checks(change_id)
    }

    async fn look_together(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        change_id: &str,
        limit: Duration,
        stop: &Stop,
    ) -> Result<Together, TaskError> {
        let commits = self.store.change_commits(change_id).await?;
        let mut projects = Vec::new();
        for (id, _) in &commits {
            projects.push(self.store.get_project(id).await?);
        }
        let home = data_dir.join("together").join(change_id);
        let work = async {
            let folders = side_by_side(&projects, &home)?;
            let places = self.set_up(vcs, &projects, &commits, &folders).await?;
            Ok::<_, TaskError>(run_all(&places, limit).await)
        };
        let made = stop.or(work).await;
        self.clear(vcs, &projects, &home).await;
        // What was stopped says nothing, so the last report stays.
        let made = made?;
        let (checks, problem) = match made {
            Ok(checks) => (checks, None),
            Err(e) => (vec![Vec::new(); commits.len()], Some(e.to_string())),
        };
        let parts = commits.into_iter().zip(checks);
        let report = Together {
            parts: parts
                .map(|((project_id, commit), checks)| TogetherPart {
                    project_id,
                    commit,
                    checks,
                })
                .collect(),
            problem,
            checked_at: now_ms(),
        };
        self.store.save_together(change_id, &report).await?;
        Ok(report)
    }

    /// Makes a folder for each project: with the commit of its task, or as the user has it when nothing changed there.
    async fn set_up(
        &self,
        vcs: &impl Vcs,
        projects: &[Project],
        commits: &Commits,
        folders: &[PathBuf],
    ) -> Result<Vec<Place>, TaskError> {
        let named = projects.iter().zip(folders);
        let beside: Env = named
            .map(|(p, folder)| (variable(&p.name), folder.to_string_lossy().into_owned()))
            .collect();
        let mut places = Vec::new();
        for ((project, (_, commit)), folder) in projects.iter().zip(commits).zip(folders) {
            let root = Path::new(&project.root_path);
            let changing = self.repository.lock().await;
            let commit = commit.as_deref().unwrap_or("HEAD");
            let tree = vcs.add_worktree(root, folder, commit).await;
            let tree = tree.map_err(|e| TaskError::Checks(format!("{}: {e}", project.name)))?;
            let remotes = vcs.push_addresses(root).await?;
            drop(changing);
            let mut env = environment(&tree.path, &remotes);
            env.extend(beside.iter().cloned());
            let own = &project.settings.verify;
            let mut builds = commands(&tree.path, own, root);
            builds.retain(|c| matches!(c.kind, CheckKind::Install | CheckKind::Build));
            places.push(Place {
                contract: contract(&tree.path, own, root),
                project: project.clone(),
                tree,
                builds,
                env,
            });
        }
        Ok(places)
    }

    /// Takes the folders away. What the commands left there is worth nothing.
    async fn clear(&self, vcs: &impl Vcs, projects: &[Project], home: &Path) {
        let _changing = self.repository.lock().await;
        for (project, folder) in projects
            .iter()
            .zip(side_by_side(projects, home).unwrap_or_default())
        {
            let root = Path::new(&project.root_path);
            let cleared = async {
                if let Some(tree) = vcs.open_worktree(root, &folder).await? {
                    vcs.restore(&tree).await?;
                }
                vcs.remove_worktree(root, &folder).await
            };
            if let Err(e) = cleared.await {
                tracing::warn!(error = %e, "a folder for checking projects together was not removed");
            }
        }
        if let Err(e) = tokio::fs::remove_dir_all(home).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(error = %e, "the folder for checking projects together was not removed");
            }
        }
    }
}

/// Builds every project in the order of the change set, then runs all contract tests. Without any of them nothing is built.
async fn run_all(places: &[Place], limit: Duration) -> Vec<Vec<Check>> {
    let mut checks = vec![Vec::new(); places.len()];
    if places.iter().all(|p| p.contract.is_none()) {
        return checks;
    }
    let is_bad = |c: &Check| c.status != CheckStatus::Passed;
    let mut broken: Option<&str> = None;
    for (place, own) in places.iter().zip(&mut checks) {
        if broken.is_none() {
            *own = run_commands(&place.tree.path, &place.builds, &place.env, limit).await;
            if own.iter().any(is_bad) {
                broken = Some(&place.project.name);
            }
        }
    }
    for (place, own) in places.iter().zip(&mut checks) {
        let Some(test) = &place.contract else {
            continue;
        };
        if let Some(name) = broken {
            let why = format!("{}, waits for the build of {name}", test.line);
            own.push(Check::new(CheckKind::Contract, CheckStatus::Skipped, why));
            continue;
        }
        let test = std::slice::from_ref(test);
        own.extend(run_commands(&place.tree.path, test, &place.env, limit).await);
    }
    checks
}

/// Where each project goes below `home`: as they lie to each other on the user's disk, so that `../shared-lib` is found.
fn side_by_side(projects: &[Project], home: &Path) -> Result<Vec<PathBuf>, TaskError> {
    let roots: Vec<&Path> = projects.iter().map(|p| Path::new(&p.root_path)).collect();
    for (project, root) in projects.iter().zip(&roots) {
        let outer = projects.iter().zip(&roots);
        for (other, around) in outer.filter(|(other, _)| other.id != project.id) {
            if root.starts_with(around) {
                let why = format!(
                    "{} lies inside {}, so they cannot stand side by side.",
                    project.name, other.name
                );
                return Err(TaskError::Checks(why));
            }
        }
    }
    let mut shared = roots.first().and_then(|r| r.parent());
    while let Some(folder) = shared.filter(|f| !roots.iter().all(|r| r.starts_with(f))) {
        shared = folder.parent();
    }
    let place = |(root, project): (&&Path, &Project)| {
        let own = shared.and_then(|s| root.strip_prefix(s).ok());
        home.join(own.unwrap_or(Path::new(&project.id)))
    };
    Ok(roots.iter().zip(projects).map(place).collect())
}

/// The environment variable that holds the folder of a project: `LODESTONE_PROJECT_SHARED_LIB`.
fn variable(name: &str) -> String {
    let word = |c: char| match c.is_ascii_alphanumeric() {
        true => c.to_ascii_uppercase(),
        false => '_',
    };
    format!(
        "LODESTONE_PROJECT_{}",
        name.chars().map(word).collect::<String>()
    )
}
