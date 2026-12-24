//! Checks all projects of a change set together: their folders side by side, each with its change, and the contract tests
//! that they have.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lodestone_domain::changes::together::{Together, TogetherPart};
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::{ChangeSet, Id, Project};
use lodestone_git::{remove_folder, Vcs, Worktree};
use lodestone_store::{now_ms, StoreError};

use crate::commands::{copy_files, environment, run_commands, Env};
use crate::detect::{commands, contract, CheckCommand};
use crate::run::TaskError;
use crate::schedule::{Desk, Scheduler};
use crate::stop::Stop;

/// The folder below Lodestone's own one in which projects stand side by side.
pub(crate) const TOGETHER: &str = "together";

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
        self.check_change_when_over(vcs, data_dir, &change_id, limit, on_change)
            .await
    }

    /// [`Scheduler::check_when_over`] for a change set.
    pub async fn check_change_when_over(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        change_id: &str,
        limit: Duration,
        on_change: impl Fn(),
    ) -> Result<bool, TaskError> {
        let change = self.store.get_change_set(change_id).await?;
        let is_over = |c: &ChangeSet| {
            let mut tasks = c.parts.iter().filter_map(|p| p.task.as_ref());
            tasks.all(|t| t.status.is_terminal())
        };
        let commits = self.store.change_commits(change_id).await?;
        let has_change = commits.iter().any(|(_, commit)| commit.is_some());
        if !is_over(&change) || !has_change || commits.len() < 2 {
            return Ok(false);
        }
        let is_known = self.last_together(vcs, change_id).await?.is_some();
        if is_known || self.checks_together(change_id).await {
            return Ok(false);
        }
        self.check_together(vcs, data_dir, change_id, limit, on_change)
            .await?;
        Ok(true)
    }

    /// What came of the last check of all projects together, when they are still as they were then.
    pub async fn last_together(
        &self,
        vcs: &impl Vcs,
        change_id: &str,
    ) -> Result<Option<Together>, StoreError> {
        let Some(last) = self.store.get_together(change_id).await? else {
            return Ok(None);
        };
        let commits = self.store.change_commits(change_id).await?;
        if !last.is_for(&commits) {
            return Ok(None);
        }
        for part in last.parts.iter().filter(|p| p.commit.is_none()) {
            let project = self.store.get_project(&part.project_id).await?;
            if own_commit(vcs, &project).await != part.own_commit {
                return Ok(None);
            }
        }
        Ok(Some(last))
    }

    /// Stops the checks in which a project takes part, and waits at most `limit` for their end. Gives the change sets of
    /// the project, so that what is left of them can be checked when it is gone. `None` when a check goes on.
    pub async fn end_checks(
        &self,
        project_id: &str,
        limit: Duration,
    ) -> Result<Option<Vec<Id>>, StoreError> {
        let changes = self.store.changes_with(project_id).await?;
        self.desk.lock().await.end_checks_of(&changes);
        let is_over = |desk: &Desk| !changes.iter().any(|id| desk.checks(id));
        Ok(self.wait_until(limit, is_over).await.then_some(changes))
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
        let mut own_commits = Vec::new();
        for (project, (_, commit)) in projects.iter().zip(&commits) {
            own_commits.push(match commit {
                Some(_) => None,
                None => own_commit(vcs, project).await,
            });
        }
        let used = commits.iter().zip(&own_commits);
        let used: Vec<_> = used
            .map(|((_, c), own)| c.as_ref().or(own.as_ref()))
            .collect();
        let home = data_dir.join(TOGETHER).join(change_id);
        let work = async {
            let folders = side_by_side(&projects, &home)?;
            // A check that could not clear up must not end all later ones.
            self.clear(vcs, &projects, &home).await;
            let places = self.set_up(vcs, &projects, &used, &folders).await?;
            if places.iter().any(|p| p.contract.is_some()) {
                require_own_variables(&projects)?;
            }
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
        let parts = commits.into_iter().zip(own_commits).zip(checks);
        let report = Together {
            parts: parts
                .map(
                    |(((project_id, commit), own_commit), checks)| TogetherPart {
                        project_id,
                        commit,
                        own_commit,
                        checks,
                    },
                )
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
        commits: &[Option<&String>],
        folders: &[PathBuf],
    ) -> Result<Vec<Place>, TaskError> {
        let named = projects.iter().zip(folders);
        let beside: Env = named
            .map(|(p, folder)| (variable(p), folder.to_string_lossy().into_owned()))
            .collect();
        let mut places = Vec::new();
        for ((project, commit), folder) in projects.iter().zip(commits).zip(folders) {
            let root = Path::new(&project.root_path);
            let changing = self.repository.lock().await;
            let no_commit = || TaskError::Checks(format!("{} has no commit.", project.name));
            let commit = commit.ok_or_else(no_commit)?;
            let tree = vcs.add_worktree(root, folder, commit).await;
            let tree = tree.map_err(|e| TaskError::Checks(format!("{}: {e}", project.name)))?;
            let remotes = vcs.push_addresses(root).await?;
            drop(changing);
            copy_files(project, &tree.path).await?;
            let mut env = environment(&project.settings, &tree.path, &remotes);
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
        discard(vcs, projects, home).await;
    }
}

/// Removes a folder with worktrees of these projects, and what their repositories know of those.
pub(crate) async fn discard(vcs: &impl Vcs, projects: &[Project], folder: &Path) {
    if let Err(e) = remove_folder(folder).await {
        tracing::warn!(error = %e, "a folder for checking projects together was not removed");
    }
    for project in projects {
        let root = Path::new(&project.root_path);
        if let Err(e) = vcs.forget_below(root, folder).await {
            tracing::warn!(project = project.name, error = %e, "a repository still knows a folder that is gone");
        }
    }
}

/// The commit that the user has in a project. `None` when nobody can tell.
async fn own_commit(vcs: &impl Vcs, project: &Project) -> Option<String> {
    vcs.head(Path::new(&project.root_path)).await.ok()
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

/// The environment variable that holds the folder of a project: `LODESTONE_PROJECT_SHARED_LIB`. A name that cannot be
/// written that way gives way to the prefix of the project's tasks.
fn variable(project: &Project) -> String {
    let name = match project.name.is_ascii() {
        true => &project.name,
        false => &project.key_prefix,
    };
    let word = |c: char| match c.is_ascii_alphanumeric() {
        true => c.to_ascii_uppercase(),
        false => '_',
    };
    let name: String = name.chars().map(word).collect();
    format!("LODESTONE_PROJECT_{name}")
}

/// A contract test must not look into the wrong project.
fn require_own_variables(projects: &[Project]) -> Result<(), TaskError> {
    let mut seen: Vec<(String, &str)> = Vec::new();
    for project in projects {
        let own = variable(project);
        if let Some((_, other)) = seen.iter().find(|(name, _)| *name == own) {
            let why = format!(
                "Contract tests would know {other} and {} by the same name, {own}. Give one of them another name in \
                 Lodestone.",
                project.name
            );
            return Err(TaskError::Checks(why));
        }
        seen.push((own, &project.name));
    }
    Ok(())
}
