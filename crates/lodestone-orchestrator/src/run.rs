//! The task loop: takes one task from ready to finished work in the user's folder, or on its plan's branch.

pub(crate) mod research;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lodestone_budget::{standing, Blocked, Period};
use lodestone_context::packet::{packet, Piece};
use lodestone_context::secrets::is_secret;
use lodestone_domain::packet::{Packet, PartKind};
use lodestone_domain::scope::Scope;
use lodestone_domain::verify::{Check, CheckKind, CheckStatus, Report};
use lodestone_domain::{
    readiness, BudgetScope, Event, Id, PermissionMode, Project, Run, RunExitStatus, RunKind, Task,
    TaskStatus, TaskWay, Timestamp,
};
use lodestone_git::{GitError, Merged, PlanBranch, Vcs, Worktree};
use lodestone_guard::GIT_FORBIDDEN;
use lodestone_library::{session_servers, SessionSkills};
use lodestone_planner::attached::{with_files, Told};
use lodestone_planner::documents::DocumentError;
use lodestone_planner::recorded::run_recorded;
use lodestone_planner::run::{numbered, task_text, Planner, PlanningError, PlanningEvent};
use lodestone_planner::templates::{LoadedTemplate, Template, TemplateError};
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::{AgentRunner, Attachment, Message, RunOutcome, RunSpec};
use lodestone_store::{event_kinds, now_ms, NewRun, NewSession, Store, StoreError, TaskReturn};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch, Mutex};

use crate::by_hand::{keep_hand_work, CLAUDE_CODE};
use crate::checkpoints::Keeper;
use crate::commands::{copy_files, environment, COMMAND_LIMIT};
use crate::context::{
    dependencies, documents, links, messages, research, said_before, told, Asking, Mapper,
};
use crate::decide::open_folder;
use crate::drift::Watch;
use crate::goback::{already_begun, cannot_go_on_there, files_back, opening, Opening, Resume};
use crate::guard::{Given, Programs};
use crate::limits::PAUSED_BY_LIMIT;
use crate::proof::{Proof, Unguarded};
use crate::schedule::Scheduler;
use crate::steer::{PAUSED_WITH_ALL, RESUMED};
use crate::stop::Stop;
use crate::verify::{verify, Before, Unverified, Work};

/// Most characters of a summary that are kept.
const MAX_SUMMARY: usize = 1_000;
/// How often a session goes on for the same message that it did not read.
const MAX_ROUNDS: u32 = 5;
/// Most ignored files that a check names.
const MAX_NAMED: usize = 5;
/// How often a commit may have to be checked again because the plan's branch moved on.
pub(crate) const MAX_MOVES: u32 = 5;

/// Why a task could not be worked on. It says nothing about the task, which is ready again.
#[derive(Debug, thiserror::Error)]
pub enum TaskError {
    /// The user did not allow the project's commands yet.
    #[error("Lodestone needs your trust in this project before it runs anything of it.")]
    NotTrusted,
    /// The task is in a state where it cannot start.
    #[error("{0}")]
    NotReady(String),
    /// The project cannot be checked on this computer.
    #[error("The project cannot be checked: {0}")]
    Checks(String),
    /// The guard of a session could not be set up, and none runs without it.
    #[error("The guard of a session cannot be set up: {0}")]
    Guard(#[from] std::io::Error),
    /// Claude Code does not ask the guard, or nobody knows.
    #[error(transparent)]
    Unguarded(#[from] Unguarded),
    /// The folder of a session that can reach the web could not be freed of what may hold secrets.
    #[error("Files that may hold secrets could not be kept from the session: {0}")]
    Secrets(std::io::Error),
    /// Git could not do something.
    #[error(transparent)]
    Git(#[from] GitError),
    /// Claude Code could not work, or the user stopped it.
    #[error(transparent)]
    Run(#[from] PlanningError),
    /// A prompt cannot be used.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// A document cannot be read.
    #[error(transparent)]
    Document(#[from] DocumentError),
    /// The session ends again and again without a look at what the user said.
    #[error("Claude Code did not read what you said to it. What it did is in the task's folder.")]
    Unread,
    /// Lodestone itself has a fault.
    #[error("Lodestone made a mistake while it worked on a task. Its log says more.")]
    Broken,
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The part of the work a task is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TaskStep {
    /// Its folder is made and the project is checked as it is.
    Preparing,
    /// Claude Code works on it.
    Working,
    /// The verifier checks the work.
    Checking,
}

/// What happens to a task.
#[derive(Debug, Clone)]
pub enum TaskEvent {
    /// The next part begins, in this attempt, counted from 1.
    Step(TaskStep, i64),
    /// What a run of Claude Code does, for the work or for the review.
    Run(PlanningEvent),
}

/// Works on tasks, one call for each. Calls at the same time must share it, as clones.
#[derive(Debug, Clone)]
pub struct TaskLoop<R, V> {
    planner: Planner<R>,
    vcs: V,
    limit: Duration,
    /// Held while the repository itself changes. Git refuses two such changes at once.
    repository: Arc<Mutex<()>>,
    /// Held while Claude Code is asked what the files are for.
    asking: Arc<Asking>,
    /// What each session is watched with.
    programs: Option<Programs>,
    /// The Claude Code that has to be seen asking the guard, and what was seen so far.
    proof: Option<(PathBuf, Proof)>,
}

/// How the reason begins of a task whose work is there and waits only for its review. While a task
/// is ready with it, the next try goes on with the review.
pub(crate) const NOT_REVIEWED: &str = "The work is there, but it was not reviewed";

/// How the reason begins of a task whose next try goes on with the files of the last one.
pub(crate) const WITH_WORK: &str = "It goes on with the work of the last try.";
/// How the reason begins of a task whose work does not fit to that of another one.
pub(crate) const SAME_LINES: &str = "Another task changed the same lines";
/// The same for one whose work does not fit to what is in the user's folder.
pub(crate) const SAME_LINES_HERE: &str = "Your folder has other changes in the same lines";

/// True for a reason that says so. It has to outlive a time in which the task waits for another one.
pub(crate) fn is_not_reviewed(reason: Option<&str>) -> bool {
    reason.is_some_and(|r| r.starts_with(NOT_REVIEWED))
}

/// True for a task whose work is in its folder and only has to be checked and reviewed.
pub(crate) fn waits_for_review(task: &Task) -> bool {
    matches!(task.status, TaskStatus::Ready | TaskStatus::NeedsHuman)
        && is_not_reviewed(task.status_reason.as_deref())
}

fn not_reviewed(why: &impl std::fmt::Display) -> String {
    format!(
        "{NOT_REVIEWED}: {why} Then choose \"Try again\": only the checks and the review are made \
         again. Or look at the change yourself, then choose \"Mark as done\"."
    )
}

/// Work of an earlier try that goes on.
struct Kept {
    tree: Worktree,
    from: From,
}

/// Where the first attempt begins.
enum From {
    /// With a new session.
    Nothing,
    /// With a new session in the files of the last try, which is told what was wrong with them.
    Files,
    /// With this session of Claude Code, which was paused.
    Session(String),
    /// Where its files went back to.
    Back(Box<TaskReturn>),
    /// With the check of what this run did, and its summary.
    Work(Box<Run>, String),
}

/// A task in its worktree, and what every attempt needs.
struct Job<'a> {
    project: &'a Project,
    task: Task,
    place: Place,
    /// When its files were taken. 0 when that was in an earlier run.
    began: Timestamp,
    before: Before,
    /// What git ignores in the folder, from before the first attempt.
    ignored: Vec<String>,
    /// What the first attempt is told, and what that is made of.
    prompt: String,
    pieces: Vec<Piece>,
    /// Pictures and PDFs of its request, for every new session.
    attachments: Vec<Attachment>,
    /// The messages of other projects among them.
    messages: Vec<Id>,
    retry: LoadedTemplate,
    stop: &'a Stop,
    /// It goes on with the files of the last try, and does so again when it is broken off.
    keeps_work: bool,
}

/// How an attempt ended.
enum Attempt {
    /// The commit is on the plan's branch, or its change is in the user's folder.
    Done { commit: String, summary: String },
    /// Something is wrong that another attempt may correct: for people, and for the next attempt.
    Refused { reason: String, problems: String },
    /// Another attempt would not help.
    Stuck(String),
    /// The work is there, but only a person can bring it to the plan's branch.
    Waiting { reason: String, summary: String },
}

impl<R: AgentRunner, V: Vcs> TaskLoop<R, V> {
    /// A loop that uses this planner's runner, database and folder.
    pub fn new(planner: Planner<R>, vcs: V) -> Self {
        Self {
            planner,
            vcs,
            limit: COMMAND_LIMIT,
            repository: Arc::default(),
            asking: Arc::default(),
            programs: None,
            proof: None,
        }
    }

    /// The same, with each session kept inside its task by these programs.
    pub fn guarded(mut self, programs: Programs) -> Self {
        self.programs = Some(programs);
        self
    }

    /// The same, but no session starts before this Claude Code was seen asking the guard.
    pub fn proved(mut self, claude: PathBuf, proof: Proof) -> Self {
        self.proof = Some((claude, proof));
        self
    }

    /// Fails unless Claude Code asks the guard. It can be another version than a moment ago.
    async fn require_guard(&self) -> Result<(), Unguarded> {
        match (&self.programs, &self.proof) {
            (Some(programs), Some((claude, proof))) => proof.require(claude, programs).await,
            _ => Ok(()),
        }
    }

    /// The same with another time limit for each of the project's commands.
    pub fn with_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// The same, with the lock that everybody holds who changes a repository.
    pub(crate) fn sharing(mut self, repository: Arc<Mutex<()>>) -> Self {
        self.repository = repository;
        self
    }

    fn store(&self) -> &Store {
        self.planner.store()
    }

    /// Checks the projects of a change set together when this task was its last one.
    pub(crate) async fn check_when_over(
        &self,
        scheduler: &Scheduler,
        task_id: &str,
        on_change: impl Fn(),
    ) -> Result<bool, TaskError> {
        let data_dir = self.planner.data_dir();
        scheduler
            .check_when_over(&self.vcs, data_dir, task_id, self.limit, on_change)
            .await
    }

    /// Works on the task until it is done or needs a person, and gives it as it is then. After an
    /// error it is ready again, with the reason, and the attempt does not count.
    pub async fn run(
        &self,
        task_id: &str,
        stop: &Stop,
        mut on_event: impl FnMut(TaskEvent) + Send,
    ) -> Result<Task, TaskError> {
        let task = self.store().get_task(task_id).await?;
        let project = self.store().get_project(&task.project_id).await?;
        if project.trusted_at.is_none() {
            return Err(TaskError::NotTrusted);
        }
        // Before its folder is made and the project is checked, which can take minutes.
        self.require_guard().await?;
        let is_research = task.is_research();
        let kept = match is_research {
            true => None,
            false => self.kept(&project, &task).await?,
        };
        let note = match is_research {
            true => self.store().research_note(task_id).await?,
            false => None,
        };
        let keeps = matches!(
            &kept,
            Some(Kept {
                from: From::Files,
                ..
            })
        );
        let has_result = note.is_some_and(|n| n.waits);
        let task = self.start(task).await?;
        let attempts = task.attempts;
        let waited = matches!(
            &kept,
            Some(Kept {
                from: From::Work(..),
                ..
            })
        );
        if let Err(why) = self.budget(&task, waited || has_result).await? {
            // Only this task used too much. The others can go on.
            let (to, reason) = match kept.map(|k| k.from) {
                Some(From::Work(..)) => (TaskStatus::NeedsHuman, not_reviewed(&why)),
                Some(_) => (TaskStatus::Paused, why.to_string()),
                None if has_result => (TaskStatus::NeedsHuman, research::not_reviewed(&why)),
                None => (TaskStatus::NeedsHuman, why.to_string()),
            };
            return Ok(self.set(task_id, to, Some(&reason)).await?);
        }
        let ended = if is_research {
            self.find_out(&project, task, stop, &mut on_event).await
        } else {
            self.work_on(&project, task, kept, stop, &mut on_event)
                .await
        };
        if let Err(e) = &ended {
            let status = self.store().get_task(task_id).await?.status;
            if let Some(why) = stop.cancelled().filter(|_| status.is_active()) {
                let to = TaskStatus::NeedsHuman;
                return Ok(self.set(task_id, to, Some(why)).await?);
            }
            if status.is_active() && is_pause(e) {
                let why = stop.is_with_all().then_some(PAUSED_WITH_ALL);
                return Ok(self.set(task_id, TaskStatus::Paused, why).await?);
            }
            let is_limited = matches!(e, TaskError::Run(PlanningError::PlanLimit { .. }));
            let is_untouched = waited && self.store().get_task(task_id).await?.attempts == attempts;
            let only_checks = is_limited && is_untouched && !self.was_paused(task_id).await?;
            if status == TaskStatus::InProgress && is_limited && !only_checks {
                // Nothing went wrong, so its session goes on there.
                let why = Some(PAUSED_BY_LIMIT);
                self.set(task_id, TaskStatus::Paused, why).await?;
                return ended;
            }
            if status.is_active() {
                let mut reason = e.to_string();
                // Nobody touched the work before its first check ended.
                if only_checks || (is_limited && !is_research) {
                    // Only the review is missing.
                    reason = format!("{NOT_REVIEWED}. {reason}");
                } else if waited && self.store().get_task(task_id).await?.attempts == 0 {
                    reason = format!("{NOT_REVIEWED}. {reason}");
                } else if self.store().get_return(task_id).await?.is_some() {
                    // No session began there yet, so one still can.
                } else if self.store().get_resume(task_id).await?.is_some() {
                    // It did not go on yet, so it still can.
                    let how = if keeps {
                        WITH_WORK.trim_end_matches('.')
                    } else {
                        RESUMED
                    };
                    reason = format!("{how}. {reason}");
                } else if let Some(own) = keep_hand_work(self.store(), task_id, &reason).await? {
                    reason = own;
                } else {
                    self.store().set_task_result(task_id, None, None).await?;
                }
                self.set(task_id, TaskStatus::Ready, Some(&reason)).await?;
            }
        }
        ended
    }

    /// True when the last session of the task was stopped in the middle, and can go on.
    async fn was_paused(&self, task_id: &str) -> Result<bool, StoreError> {
        let runs = self.store().list_task_runs(task_id).await?;
        let last = runs.iter().find(|r| r.kind == RunKind::Execute);
        Ok(last.is_some_and(|r| r.exit_status == RunExitStatus::Paused))
    }

    async fn work_on(
        &self,
        project: &Project,
        task: Task,
        kept: Option<Kept>,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Task, TaskError> {
        let clean = worktree_of(self.planner.data_dir(), project, &task).with_extension("before");
        let base = kept.as_ref().map(|k| k.tree.base.clone());
        let prepared = self
            .prepare(project, task, base, stop, &mut *on_event)
            .await;
        let Some(kept) = kept else {
            let (job, tree) = prepared?;
            return self.attempts(job, tree, From::Nothing, on_event).await;
        };
        let root = Path::new(&project.root_path);
        let changing = self.repository.lock().await;
        if let Err(e) = self.vcs.remove_worktree(root, &clean).await {
            tracing::warn!(error = %e, "a worktree was not removed");
        }
        drop(changing);
        let (mut job, _) = prepared?;
        job.keeps_work = matches!(kept.from, From::Files);
        let remotes = self.vcs.push_addresses(root).await?;
        copy_files(project, &kept.tree.path).await?;
        job.before.env = environment(&project.settings, &kept.tree.path, &remotes);
        let keeps_work = job.keeps_work;
        let id = job.task.id.clone();
        let ended = self.attempts(job, kept.tree, kept.from, on_event).await;
        if keeps_work && ended.is_ok() {
            self.store().forget_going_on(&id).await?;
        }
        ended
    }

    /// The work of an earlier try that goes on: only its review is missing, it was paused, or its files
    /// went back to a checkpoint.
    async fn kept(&self, project: &Project, task: &Task) -> Result<Option<Kept>, TaskError> {
        let data_dir = self.planner.data_dir();
        let ready = task.status == TaskStatus::Ready;
        if let Some(back) = self.store().get_return(&task.id).await?.filter(|_| ready) {
            let Some(mut tree) = open_folder(&self.vcs, data_dir, project, task).await? else {
                return Ok(None);
            };
            if !back.put_back {
                tree = files_back(self.store(), &self.vcs, &tree, &back).await?;
                self.store().files_are_back(&task.id).await?;
            }
            let from = From::Back(Box::new(back));
            return Ok(Some(Kept { tree, from }));
        }
        let resumed = self.store().get_resume(&task.id).await?.filter(|_| ready);
        if resumed.is_none() && !waits_for_review(task) {
            return Ok(None);
        }
        let Some(tree) = open_folder(&self.vcs, data_dir, project, task).await? else {
            return Ok(None);
        };
        if let Some(resumed) = resumed {
            let keeps = task
                .status_reason
                .as_deref()
                .is_some_and(|r| r.contains(WITH_WORK));
            let from = match resumed.session_id {
                Some(session) => From::Session(session),
                None if keeps => From::Files,
                None => From::Nothing,
            };
            return Ok(Some(Kept { tree, from }));
        }
        let runs = self.store().list_task_runs(&task.id).await?;
        let run = runs.into_iter().find(|r| r.kind == RunKind::Execute);
        let summary = task.summary.clone().unwrap_or_default();
        let from = run.map(|run| From::Work(Box::new(run), summary));
        Ok(from.map(|from| Kept { tree, from }))
    }

    /// Asks the task's own limit before anything is made or run for it. Work that is there may be
    /// reviewed until the limit itself. The other limits are asked before each run.
    async fn budget(&self, task: &Task, review: bool) -> Result<Result<(), Blocked>, StoreError> {
        let id = Some(task.id.as_str());
        let standing = standing(self.store(), &task.project_id, id, Period::now()).await?;
        let asked = if review {
            standing.may_go_on()
        } else {
            standing.may_start()
        };
        Ok(asked.or_else(|why| match why.scope {
            BudgetScope::Task => Err(why),
            _ => Ok(()),
        }))
    }

    /// What was wrong with the attempt before, when the work was interrupted between two, or `goes_on` with it.
    async fn earlier_problems(
        &self,
        task: &Task,
        goes_on: bool,
    ) -> Result<Option<String>, StoreError> {
        if task.attempts == 0 && !goes_on {
            return Ok(None);
        }
        let runs = self.store().list_task_runs(&task.id).await?;
        let mut done = runs.iter().filter(|r| r.kind == RunKind::Execute);
        let problems = done.find_map(|run| match (&run.report, run.exit_status) {
            (Some(report), _) => Some(report.problems()),
            (
                None,
                RunExitStatus::MaxTurns | RunExitStatus::LoopDetected | RunExitStatus::Drifted,
            ) => Some(stopped_early(run.error.as_deref().unwrap_or_default())),
            _ => None,
        });
        Ok(problems.filter(|p| !p.is_empty()))
    }

    async fn set(
        &self,
        id: &str,
        to: TaskStatus,
        reason: Option<&str>,
    ) -> Result<Task, StoreError> {
        self.store().set_task_status(id, to, reason).await
    }

    /// Moves a task that can start to `in_progress`.
    async fn start(&self, task: Task) -> Result<Task, TaskError> {
        let not_ready = |why: &str| Err(TaskError::NotReady(format!("{} {why}", task.key)));
        if task.is_research() && task.acceptance_criteria.is_empty() {
            return not_ready(
                "needs acceptance criteria: the questions that its result must answer.",
            );
        }
        let has_no_paths = task.scope_paths.is_empty() && !task.is_research();
        if task.acceptance_criteria.is_empty() || has_no_paths {
            return not_ready("needs acceptance criteria and paths it may change.");
        }
        if let Err(e) = Scope::new(&task.scope_paths) {
            return not_ready(&format!("has a path that cannot be used. {e}"));
        }
        let all = self.store().list_tasks_to_start(&task.project_id).await?;
        match task.status {
            TaskStatus::Todo | TaskStatus::Ready => {
                if !readiness::ready_tasks(&all, &[])
                    .iter()
                    .any(|t| t.id == task.id)
                {
                    return not_ready("waits for another task.");
                }
            }
            // A person looked at it and wants it tried again.
            TaskStatus::Failed | TaskStatus::NeedsHuman => {
                self.store().reset_task_attempts(&task.id).await?;
            }
            status => return not_ready(&format!("cannot start: it is {status}.")),
        }
        self.set(&task.id, TaskStatus::Ready, None).await?;
        Ok(self.set(&task.id, TaskStatus::InProgress, None).await?)
    }

    /// Everything before the first attempt. What is wrong here is no fault of the task. With a
    /// `base`, the task's own folder has work in it, so a clean one beside it is looked at.
    async fn prepare<'a>(
        &self,
        project: &'a Project,
        task: Task,
        base: Option<String>,
        stop: &'a Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<(Job<'a>, Worktree), TaskError> {
        on_event(TaskEvent::Step(TaskStep::Preparing, task.attempts + 1));
        let templates = self.planner.templates(project);
        let (first, retry) = (
            templates.load(match task.way.is_quick() {
                true => Template::Quick,
                false => Template::Task,
            })?,
            templates.load(Template::Retry)?,
        );
        templates.load(Template::Review)?;
        templates.load(Template::DesignReview)?;
        templates.load(Template::Purposes)?;
        templates.load(Template::Watch)?;

        let place = place_of(self.store(), &task).await?;
        let began = if base.is_some() { 0 } else { now_ms() };
        let root = Path::new(&project.root_path);
        let mut folder = worktree_of(self.planner.data_dir(), project, &task);
        if base.is_some() {
            folder.set_extension("before");
        }
        let changing = self.repository.lock().await;
        let tip = match (&base, &place) {
            // It goes on with what it has. Where the user is now counts only at its end.
            (Some(base), Place::Folder(_)) => base.clone(),
            (Some(_), Place::Branch(branch)) => self.vcs.open_branch(root, branch).await?,
            (None, _) => newest(self.store(), &self.vcs, project, &place).await?,
        };
        if base.is_none() {
            // They were in the folder that is made afresh.
            self.store().forget_checkpoints(&task.id).await?;
            self.store().forget_going_on(&task.id).await?;
            self.store().take_back_messages(&task.id).await?;
        }
        let tip = base.unwrap_or(tip);
        let tree = self.vcs.add_worktree(root, &folder, &tip).await?;
        let remotes = self.vcs.push_addresses(root).await?;
        drop(changing);
        copy_files(project, &tree.path).await?;

        let all = self.store().list_tasks(&project.id).await?;
        // It was checked before it got there, unless a person accepted it as it was.
        let checked = |t: &Task| t.commit_sha.as_ref() == Some(&tip) && t.status_reason.is_none();
        let known = all.iter().any(checked);
        let env = environment(&project.settings, &tree.path, &remotes);
        let before = if task.way.has_checks() {
            let look = Before::look(project, &tree.path, known, env, self.limit);
            stop.or(look).await?
        } else {
            let look = Before::set_up_only(project, &tree.path, env, self.limit);
            stop.or(look).await?
        };
        if let Some(check) = before.problem() {
            let output = check.output.as_deref().unwrap_or_default();
            let text = format!("{}\n{output}", check.detail);
            return Err(TaskError::Checks(text.trim_end().to_owned()));
        }
        let failed = before.checks.iter().find(|c| {
            c.status == CheckStatus::Failed && matches!(c.kind, CheckKind::Build | CheckKind::Test)
        });
        if let Some(check) = failed.filter(|_| tree.path.join(".gitmodules").exists()) {
            return Err(TaskError::Checks(format!(
                "{} The project has submodules, and Lodestone cannot fill their folders yet, so \
                 no task could pass.",
                check.detail
            )));
        }
        // What the checks left there is not the task's.
        self.vcs.restore(&tree).await?;
        let ignored = self.vcs.ignored(&tree).await?;

        let mapper = Mapper {
            planner: &self.planner,
            vcs: &self.vcs,
            asking: &self.asking,
            stop,
        };
        let mut pass_on = |event| on_event(TaskEvent::Run(event));
        let map = match task.way.is_quick() {
            true => None,
            false => Some(mapper.map(project, &task, &tree, &mut pass_on).await?),
        };

        let (rules, architecture) = documents(self.store(), project).await?;
        let done = dependencies(&task, &all);
        let found = research(self.store(), project, &task, &all).await?;
        let agreed = links(self.store(), project, &task).await?;
        let (told, messages) = messages(self.store(), project).await?;
        let material = self.store().task_material(&task.id).await?;
        let Told {
            text,
            files: attachments,
        } = with_files(&task_text(&task), &material);
        let criteria = numbered(&task.acceptance_criteria);
        let git_rules = told_git_rules(&project.settings.branches.rules);
        let Some(map) = map else {
            let prompt = first.fill(&[
                ("task", &text),
                ("rules", &rules.text),
                ("links", &agreed.text),
                ("messages", &told.text),
                ("checks", &(before.for_prompt() + &git_rules)),
            ]);
            let own = Piece::task(text, task.feedback.is_some());
            let job = Job {
                project,
                task,
                place,
                began,
                before,
                ignored,
                prompt,
                pieces: vec![own, rules, agreed, told],
                attachments,
                messages,
                retry,
                stop,
                keeps_work: false,
            };
            return Ok((job, tree));
        };
        let scope = listed(&task.scope_paths);
        // Not even the name of a file with secrets: it would be read first.
        let mut files = task.context_files.clone();
        files.retain(|f| !is_secret(f));
        let files = listed(&files);
        let prompt = first.fill(&[
            ("rules", rules.text.as_str()),
            ("architecture", &architecture.text),
            ("task", &text),
            ("criteria", &criteria),
            ("scope", &scope),
            ("files", &files),
            ("dependencies", &done.text),
            ("research", &found.text),
            ("links", &agreed.text),
            ("messages", &told.text),
            ("map", &map.text),
            ("checks", &(before.for_prompt() + &git_rules)),
        ]);
        let whole = [text, criteria, scope, files].join("\n");
        let own = Piece::task(whole, task.feedback.is_some());
        let pieces = vec![rules, architecture, own, done, found, agreed, told, map];
        let job = Job {
            project,
            task,
            place,
            began,
            before,
            ignored,
            prompt,
            pieces,
            attachments,
            messages,
            retry,
            stop,
            keeps_work: false,
        };
        Ok((job, tree))
    }

    async fn attempts(
        &self,
        mut job: Job<'_>,
        mut tree: Worktree,
        mut from: From,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Task, TaskError> {
        let id = job.task.id.clone();
        let root = Path::new(&job.project.root_path);
        let max = i64::from(job.project.settings.max_attempts);
        let goes_on = matches!(from, From::Files);
        let mut told = match self.earlier_problems(&job.task, goes_on).await? {
            Some(problems) => {
                let said = said_before(self.store(), &id).await?;
                again(&job, &tree, &problems, job.task.attempts.max(1), &said)
            }
            None if goes_on => packet(already_begun(&job.prompt, &tree.base), &job.pieces),
            None => packet(job.prompt.clone(), &job.pieces),
        };
        loop {
            let from = std::mem::replace(&mut from, From::Nothing);
            let attempt = self
                .attempt(&job, &mut tree, told, from, &mut *on_event)
                .await?;
            let used = self.store().increment_task_attempts(&id).await?;
            if !matches!(attempt, Attempt::Done { .. }) {
                self.store().set_task_result(&id, None, None).await?;
            }
            let (reason, problems) = match attempt {
                Attempt::Done { commit, summary } => {
                    self.store()
                        .set_task_result(&id, Some(&summary), Some(&commit))
                        .await?;
                    let done = self.set(&id, TaskStatus::Done, None).await?;
                    let _changing = self.repository.lock().await;
                    if let Err(e) = self.vcs.remove_worktree(root, &tree.path).await {
                        tracing::warn!(error = %e, "a worktree was not removed");
                    }
                    return Ok(done);
                }
                Attempt::Stuck(reason) => {
                    // Its folder stays: the person may want to look.
                    let to = TaskStatus::NeedsHuman;
                    return Ok(self.set(&id, to, Some(&reason)).await?);
                }
                Attempt::Waiting { reason, summary } => {
                    let store = self.store();
                    store.set_task_result(&id, Some(&summary), None).await?;
                    let to = TaskStatus::NeedsHuman;
                    return Ok(self.set(&id, to, Some(&reason)).await?);
                }
                Attempt::Refused { reason, problems } => (reason, problems),
            };
            self.set(&id, TaskStatus::Failed, Some(&reason)).await?;
            if used >= max {
                let to = TaskStatus::NeedsHuman;
                return Ok(self.set(&id, to, Some(&reason)).await?);
            }
            self.set(&id, TaskStatus::Ready, Some(&reason)).await?;
            job.task = self.set(&id, TaskStatus::InProgress, Some(&reason)).await?;
            let said = said_before(self.store(), &id).await?;
            told = again(&job, &tree, &problems, used, &said);
        }
    }

    /// One session of Claude Code, and the check of what it did. With work that is
    /// there, only the check.
    async fn attempt(
        &self,
        job: &Job<'_>,
        tree: &mut Worktree,
        told: Packet,
        from: From,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Attempt, TaskError> {
        job.stop.check()?;
        let number = job.task.attempts + 1;
        let worked = match from {
            From::Work(run, summary) if self.store().begin_check(&job.task.id).await? => {
                Ok((*run, summary))
            }
            // The user said something since then.
            From::Work(run, _) => {
                let opening = run.session_id.map_or(Opening::new(told), Opening::going_on);
                self.work(job, tree, opening, &mut *on_event).await
            }
            From::Nothing | From::Files => {
                self.work(job, tree, Opening::new(told), &mut *on_event)
                    .await
            }
            From::Session(session) => {
                let mut opening = Opening::going_on(session);
                opening.otherwise = Some(match job.task.attempts {
                    0 => {
                        let said = said_before(self.store(), &job.task.id).await?;
                        packet(already_begun(&job.prompt, &tree.base) + &said, &job.pieces)
                    }
                    // It tells about the folder and what was wrong there.
                    _ => told,
                });
                self.work(job, tree, opening, &mut *on_event).await
            }
            From::Back(back) => {
                let (store, vcs) = (self.store(), &self.vcs);
                let opening = opening(store, vcs, tree, &back, &job.prompt, &job.pieces);
                self.work(job, tree, opening.await?, &mut *on_event).await
            }
        };
        let (run, summary) = match worked {
            Ok(done) => done,
            // The session itself went wrong, and a new one may do better.
            Err(TaskError::Run(PlanningError::Run {
                status:
                    RunExitStatus::MaxTurns | RunExitStatus::LoopDetected | RunExitStatus::Drifted,
                message,
            })) => {
                // A new one would only find the same in its way.
                let runs = self.store().list_task_runs(&job.task.id).await?;
                let run = runs.into_iter().find(|r| r.kind == RunKind::Execute);
                if let Some(run) = run {
                    if let Some(what) = self.blocker(&run).await? {
                        return Ok(Attempt::Stuck(cannot_go_on(&what)));
                    }
                }
                return Ok(Attempt::Refused {
                    problems: stopped_early(&message),
                    reason: message,
                });
            }
            // Only this task used too much. The others can go on.
            Err(TaskError::Run(PlanningError::Budget(why))) if why.scope == BudgetScope::Task => {
                return Ok(Attempt::Stuck(why.to_string()))
            }
            // It is no reason to throw the work away.
            Err(e @ TaskError::Unread) => return Ok(Attempt::Stuck(e.to_string())),
            Err(e) => return Err(e),
        };
        if let Some(what) = self.blocker(&run).await? {
            return Ok(Attempt::Stuck(cannot_go_on(&what)));
        }
        self.check(job, tree, &run, summary, number, on_event).await
    }

    /// What the session of a run said is in the way of its task.
    async fn blocker(&self, run: &Run) -> Result<Option<String>, StoreError> {
        let task_id = run.task_id.as_deref().unwrap_or_default();
        let events = self.store().list_task_events(task_id).await?;
        let own = |e: &&Event| {
            e.kind == event_kinds::BLOCKER_REPORTED && e.payload["run_id"] == run.id.as_str()
        };
        let said = events.iter().rev().find(own);
        Ok(said.and_then(|e| e.payload["what"].as_str().map(str::to_owned)))
    }

    /// Works on the task until its session is done and has read everything that the user said. The
    /// task is `verifying` then, unless something is in its way.
    async fn work(
        &self,
        job: &Job<'_>,
        tree: &Worktree,
        mut opening: Opening,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<(Run, String), TaskError> {
        on_event(TaskEvent::Step(TaskStep::Working, job.task.attempts + 1));
        job.stop.check_pause()?;
        let (mut unread, mut rounds) = (Vec::new(), 0);
        loop {
            let session = self.session(job, tree, &opening, &mut *on_event).await;
            let otherwise = opening.otherwise.take();
            let (run, outcome) = match (session, otherwise) {
                // When it had begun, this is something else.
                (Err(e), Some(told))
                    if cannot_go_on_there(&e) && self.waits_to_begin(job).await? =>
                {
                    tracing::warn!(task = job.task.key, error = %e, "a new session goes on instead");
                    self.forget_beginning(&job.task.id).await?;
                    opening = Opening::new(told);
                    continue;
                }
                (session, _) => session?,
            };
            let messages = self.store().list_messages(&job.task.id).await?;
            let missed = messages.into_iter().filter(|m| m.heard_at.is_none());
            let missed: Vec<_> = missed.map(|m| m.id).collect();
            // One more can come until the check begins.
            if missed.is_empty()
                && (self.blocker(&run).await?.is_some()
                    || self.store().begin_check(&job.task.id).await?)
            {
                let said = outcome.result_text.unwrap_or_default();
                return Ok((run, start_of(said.trim(), MAX_SUMMARY)));
            }
            // What comes new each time is no reason to give up.
            let again = missed.iter().any(|id| unread.contains(id));
            rounds = if again { rounds + 1 } else { 1 };
            if rounds >= MAX_ROUNDS {
                return Err(TaskError::Unread);
            }
            unread = missed;
            if let Some(session) = outcome.session_id {
                opening = Opening::going_on(session);
            }
        }
    }

    /// True while no session has gone on yet where the task was paused or went back to.
    async fn waits_to_begin(&self, job: &Job<'_>) -> Result<bool, StoreError> {
        self.store().is_to_go_on(&job.task.id).await
    }

    /// Forgets how the newest session of a task began: it did not. Its run stays, with the reason.
    async fn forget_beginning(&self, task_id: &str) -> Result<(), StoreError> {
        let runs = self.store().list_task_runs(task_id).await?;
        if let Some(run) = runs.iter().find(|r| r.kind == RunKind::Execute) {
            self.store().forget_run_session(&run.id).await?;
        }
        Ok(())
    }

    /// Gives a session what it needs to go on with an earlier one.
    async fn go_on_with(
        &self,
        spec: &mut RunSpec,
        task_id: &str,
        resume: &Resume,
    ) -> Result<(), StoreError> {
        let runs = self.store().list_task_runs(task_id).await?;
        let own = runs
            .iter()
            .filter(|r| r.session_id.as_ref() == Some(&resume.session));
        spec.cost_before = own.map(|r| r.usage.cost_usd).sum();
        spec.resume = Some(resume.session.clone());
        spec.resume_at = resume.from.as_ref().map(|place| place.message.clone());
        spec.fork = resume.from.is_some();
        Ok(())
    }

    /// One session of Claude Code for the task.
    async fn session(
        &self,
        job: &Job<'_>,
        tree: &Worktree,
        opening: &Opening,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<(Run, RunOutcome), TaskError> {
        self.require_guard().await?;
        let (told, resume) = (opening.told.clone(), opening.resume.as_ref());
        let mut messages = self.store().list_messages(&job.task.id).await?;
        messages.retain(|m| !resume.is_some_and(|r| r.knows(m)));
        let mut spec = work_spec(job.project, &job.task, &tree.path, told.prompt.clone());
        if let Some(resume) = resume {
            self.go_on_with(&mut spec, &job.task.id, resume).await?;
        } else {
            spec.attachments.clone_from(&job.attachments);
        }
        spec.env = job.before.env.clone();
        let log = self.planner.new_log_path();
        let watched = match &self.programs {
            Some(programs) => {
                let library = self.store().list_library(&job.project.workspace_id).await?;
                let given = Given {
                    db: &self.store().file().await?,
                    servers: session_servers(&library, &job.project.id),
                    skills: SessionSkills::for_task(&library, &job.project.id, &job.task.tags),
                };
                Some(programs.watch(&mut spec, job.project, &job.task, &log, given)?)
            }
            None => None,
        };
        spec.log_path = Some(log);
        // A session that goes on is not told them: it knows only what it was told at its beginning.
        let has_messages = told.parts.iter().any(|p| p.kind == PartKind::Messages);
        let new_run = NewRun {
            project_id: job.project.id.clone(),
            task_id: Some(job.task.id.clone()),
            kind: RunKind::Execute,
            model: spec.model.clone().unwrap_or_default(),
            log_path: spec.log_path.as_ref().map(|p| p.display().to_string()),
            packet: Some(told),
        };
        let held = NewSession {
            task_id: job.task.id.clone(),
            tool: CLAUDE_CODE.into(),
            tool_session: resume
                .filter(|r| r.from.is_none())
                .map(|r| r.session.clone()),
            folder: tree.path.display().to_string(),
        };
        let held = self.store().begin_session(&held).await?;
        let keeper = Keeper::begin(self.store(), &self.vcs, tree, &job.task, resume).await;
        let (mut listener, steps) = keeper.listen();
        let keep = keeper.keep(steps, new_run.log_path.clone().unwrap_or_default());
        let (session, canceller) = watch::channel(None);
        let (end, ended) = watch::channel(false);
        let (tell, heard) = mpsc::unbounded_channel();
        let (read, mut reads) = mpsc::unbounded_channel();
        let begins = read.clone();
        let mut begun = false;
        let pass_on = move |event| {
            if let PlanningEvent::Started {
                steering: Some(steering),
                ..
            } = &event
            {
                for m in messages.drain(..) {
                    let (id, text) = (m.id, m.text);
                    steering.say(Message { id, text });
                }
            }
            job.stop.follow(&event);
            match event {
                PlanningEvent::Heard(message) => {
                    // Its end is waited for as long as the run goes on.
                    let _ = read.send(Noted::Heard(message));
                    return;
                }
                PlanningEvent::Step(step) => {
                    listener.hear(&step);
                    // Words are no proof: a missing connection is told in some too.
                    if !begun && matches!(step, StreamEvent::ToolUse { .. }) {
                        begun = true;
                        let _ = begins.send(Noted::Begun);
                    }
                    // Nobody listens when the session is not watched.
                    let _ = tell.send(step);
                    return;
                }
                PlanningEvent::Started { ref canceller, .. } => {
                    session.send_replace(Some(canceller.clone()));
                    listener.started();
                }
                PlanningEvent::Circles {
                    error,
                    count,
                    first_call,
                } => {
                    listener.circles(error, count, first_call);
                    return;
                }
                PlanningEvent::Doing(_) => {}
            }
            on_event(TaskEvent::Run(event));
        };
        let runner = self.planner.runner();
        let worked = async {
            // Dropped with the run, and `note` and `keep` end with it.
            let mut pass_on = pass_on;
            let worked = run_recorded(runner, self.store(), new_run, spec, &mut pass_on).await;
            end.send_replace(true);
            worked
        };
        let note = async {
            while let Some(noted) = reads.recv().await {
                let kept = match &noted {
                    Noted::Heard(message) => self.store().message_heard(message).await,
                    // The work of the last try is not lost when this session breaks off.
                    Noted::Begun if job.keeps_work => Ok(()),
                    Noted::Begun => self.store().forget_going_on(&job.task.id).await,
                };
                if matches!(noted, Noted::Begun) && has_messages {
                    let told = self.store().messages_told(&job.messages, &job.task.id);
                    if let Err(e) = told.await {
                        tracing::warn!(error = %e, "it was not kept that a task was told messages");
                    }
                }
                if let Err(e) = kept {
                    tracing::warn!(?noted, error = %e, "it was not kept what a session did");
                }
            }
        };
        // Its files are there as long as the session runs.
        let looks = async {
            // A quick request is over before a look at it would help.
            let watched = watched.as_ref().filter(|_| !job.task.way.is_quick())?;
            let watch = Watch {
                planner: &self.planner,
                project: job.project,
                task: &job.task,
                folder: &tree.path,
                advice: watched.advice(),
                session: canceller,
                ended,
            };
            watch.look(heard).await
        };
        let (worked, left, (), ()) = tokio::join!(worked, looks, note, keep);
        let name = worked.as_ref().ok().and_then(|(_, o)| o.session_id.clone());
        self.store().end_session(&held, name.as_deref()).await?;
        let (run, outcome) = worked.map_err(|e| with_reason(e, left))?;
        let done = RunExitStatus::Success;
        let run = self.store().finish_run(&run.id, done, None).await?;
        if !job.keeps_work {
            self.store().forget_going_on(&job.task.id).await?;
        }
        Ok((run, outcome))
    }

    /// Verifies the work and brings it to its place. When other work got there meanwhile, the
    /// two together are verified again.
    async fn check(
        &self,
        job: &Job<'_>,
        tree: &mut Worktree,
        run: &Run,
        summary: String,
        number: i64,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Attempt, TaskError> {
        let root = Path::new(&job.project.root_path);
        // The commit will not have what git ignores, so the checks must do without it too.
        let mut left_out = self.vcs.ignored(tree).await?;
        left_out.retain(|path| !job.ignored.contains(path));
        self.vcs.remove_ignored(tree, &left_out).await?;
        for _ in 0..=MAX_MOVES {
            on_event(TaskEvent::Step(TaskStep::Checking, number));
            let changes = self.vcs.collect(tree).await?;
            if changes.is_empty() {
                return Ok(Attempt::Stuck(nothing_done(&summary)));
            }
            let patch = self.vcs.diff(tree).await?;
            // Without them, the review takes it for a mistake that the work follows them.
            let links = links(self.store(), job.project, &job.task).await?;
            let messages = told(self.store(), &job.task).await?;
            let (rules, _) = documents(self.store(), job.project).await?;
            let work = Work {
                project: job.project,
                task: &job.task,
                tree,
                changes: &changes,
                patch: &patch,
                links: &links.text,
                messages: &messages.text,
                rules: &rules.text,
            };
            let mut pass_on = |event| {
                job.stop.follow(&event);
                on_event(TaskEvent::Run(event));
            };
            let verified = verify(
                &self.planner,
                work,
                &job.before,
                self.limit,
                job.stop,
                &mut pass_on,
            )
            .await;
            if let Err(Unverified {
                report: Some(report),
                ..
            }) = &verified
            {
                // A person who judges the work alone wants to know what the build and the tests said.
                self.store().set_run_report(&run.id, report).await?;
            }
            if verified.is_err() {
                // The work may be used as it is now. What the checks and the dev server wrote is no part of it.
                self.vcs.restore(tree).await?;
            }
            let mut report = match verified.map_err(|e| e.why) {
                // The work may be right. A person can judge it, and it is still in its folder.
                Err(PlanningError::Rejected(why)) => {
                    return Ok(Attempt::Stuck(format!(
                        "The review gave no answer that can be used, twice.\n{why}"
                    )))
                }
                Err(e @ PlanningError::PlanLimit { .. }) => {
                    // The next try goes on with the review.
                    let id = &job.task.id;
                    self.store()
                        .set_task_result(id, Some(&summary), None)
                        .await?;
                    return Err(e.into());
                }
                Err(PlanningError::Budget(why)) => {
                    return Ok(Attempt::Waiting {
                        reason: not_reviewed(&why),
                        summary,
                    })
                }
                report => report?,
            };
            note_left_out(&mut report, &job.task, &left_out);
            self.store().set_run_report(&run.id, &report).await?;
            if let Some(attempt) = refused(&report, job.task.way) {
                self.vcs.restore(tree).await?;
                return Ok(attempt);
            }
            job.stop.check()?;
            let has_rules = !job.project.settings.branches.rules.trim().is_empty();
            let message = message(&job.task, &summary, has_rules);
            let commit = self.vcs.commit(tree, &message).await?;
            // Noted before it reaches the branch. So a killed Lodestone finds out how far it was.
            self.store()
                .set_task_result(&job.task.id, Some(&summary), Some(&commit))
                .await?;
            let changing = self.repository.lock().await;
            let mut merged = bring(&self.vcs, root, tree, &job.place, &job.task.id).await;
            if matches!(job.place, Place::Folder(_)) && !self.others_ended(job).await? {
                // Only the user went on in their folder. Another check would hold their open edits against the task, and
                // nothing is committed here. So it comes there as soon as it fits.
                for _ in 0..MAX_MOVES {
                    let Ok(Merged::Moved(moved)) = &merged else {
                        break;
                    };
                    *tree = moved.clone();
                    let commit = self.vcs.head(&tree.path).await?;
                    self.store()
                        .set_task_result(&job.task.id, Some(&summary), Some(&commit))
                        .await?;
                    merged = bring(&self.vcs, root, tree, &job.place, &job.task.id).await;
                }
            }
            drop(changing);
            if let Err(e @ (GitError::CheckedOut { .. } | GitError::FolderWaits(_))) = &merged {
                let reason =
                    format!("The work passed every check. {e} Then choose \"Mark as done\".");
                return Ok(Attempt::Waiting { reason, summary });
            }
            match merged? {
                Merged::Done(commit) => return Ok(Attempt::Done { commit, summary }),
                Merged::Moved(moved) => *tree = moved,
                Merged::Conflict(files) => {
                    let reason = same_lines(&job.place, &files);
                    return Ok(Attempt::Waiting { reason, summary });
                }
            }
        }
        let why = match job.place {
            Place::Branch(_) => "The plan's branch changed each time the work was checked.",
            Place::Folder(_) => "Other tasks ended each time the work was checked. Choose \"Mark as done\" to put it in your folder as it is.",
        };
        Ok(Attempt::Stuck(why.into()))
    }

    /// Whether another task of the project was finished since this one took its files.
    async fn others_ended(&self, job: &Job<'_>) -> Result<bool, StoreError> {
        let all = self.store().list_tasks(&job.project.id).await?;
        let ended = |t: &Task| {
            t.status == TaskStatus::Done && t.commit_sha.is_some() && t.updated_at >= job.began
        };
        Ok(all.iter().any(|t| t.id != job.task.id && ended(t)))
    }
}

/// What is kept about a session while it goes on.
#[derive(Debug)]
enum Noted {
    /// It has read this message of the user.
    Heard(String),
    /// It works, so the task has gone on.
    Begun,
}

/// What the next attempt is told, with what was wrong with the last one and what that `said` to linked projects.
fn again(job: &Job<'_>, tree: &Worktree, problems: &str, attempt: i64, said: &str) -> Packet {
    let problems = Piece::problems(problems, attempt);
    let prompt = job.retry.fill(&[
        ("prompt", &job.prompt),
        ("base", &tree.base),
        ("problems", &problems.text),
    ]);
    packet(
        prompt + said,
        &[job.pieces.as_slice(), &[problems]].concat(),
    )
}

/// True when the task ended because the user paused it.
fn is_pause(error: &TaskError) -> bool {
    matches!(
        error,
        TaskError::Run(PlanningError::Run {
            status: RunExitStatus::Paused,
            ..
        })
    )
}

fn cannot_go_on(what: &str) -> String {
    format!("Claude Code cannot go on: {what}")
}

/// Says also what a session did that left its task.
fn with_reason(error: PlanningError, left: Option<String>) -> PlanningError {
    match (error, left) {
        (
            PlanningError::Run {
                status: status @ RunExitStatus::Drifted,
                message,
            },
            Some(why),
        ) => PlanningError::Run {
            status,
            message: format!("{message} {why}"),
        },
        (error, _) => error,
    }
}

fn stopped_early(message: &str) -> String {
    format!("The attempt was stopped before its end: {message}")
}

/// Where the folders of a project's tasks are, each named by the id of its task.
pub(crate) fn worktrees_of(data_dir: &Path, project: &Project) -> PathBuf {
    data_dir.join("worktrees").join(&project.id)
}

/// Says what of the task's own files is not part of the change, because git ignores it. The checks
/// ran without it.
fn note_left_out(report: &mut Report, task: &Task, left_out: &[String]) {
    let Ok(scope) = Scope::new(&task.scope_paths) else {
        return;
    };
    let own = |p: &&String| scope.allows(p.trim_end_matches('/'));
    let own: Vec<&str> = left_out.iter().filter(own).map(String::as_str).collect();
    if own.is_empty() {
        return;
    }
    let more = if own.len() > MAX_NAMED { ", ..." } else { "" };
    let names = own[..own.len().min(MAX_NAMED)].join(", ");
    let note = format!(" Removed before the checks, because git ignores it: {names}{more}.");
    // With what failed, so that the next attempt reads it.
    let failed = |c: &Check| c.status == CheckStatus::Failed;
    let at = report.checks.iter().position(failed);
    if let Some(check) = report.checks.get_mut(at.unwrap_or_default()) {
        check.detail.push_str(&note);
    }
}

/// What the report means when it is not a pass.
fn refused(report: &Report, way: TaskWay) -> Option<Attempt> {
    if let Some(check) = report.unavailable() {
        return Some(Attempt::Stuck(check.detail.clone()));
    }
    let is_right = match way.is_quick() {
        true => report.nothing_failed(),
        false => report.passed(),
    };
    (!is_right).then(|| Attempt::Refused {
        reason: report.reason(),
        problems: report.problems(),
    })
}

/// The folder a task is worked on in, when it has one. Its key would change with the prefix.
pub(crate) fn worktree_of(data_dir: &Path, project: &Project, task: &Task) -> PathBuf {
    worktrees_of(data_dir, project).join(&task.id)
}

/// Where the finished work of a task goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// As a commit to this branch, which nobody has checked out.
    Branch(PlanBranch),
    /// Into the user's own folder, not committed, while this branch is checked out there.
    Folder(String),
}

pub(crate) async fn place_of(store: &Store, task: &Task) -> Result<Place, TaskError> {
    let (name, in_folder) = store.place_for_task(task).await?;
    if in_folder {
        return Ok(Place::Folder(name));
    }
    let branch = PlanBranch::new(&name).ok_or_else(|| {
        TaskError::NotReady(format!("{name} is not a branch Lodestone may write to."))
    })?;
    Ok(Place::Branch(branch))
}

/// The commit that a task begins with. For the user's folder that is what is in it now, also what is not committed. For a
/// branch it is its last commit: what was merged into its base meanwhile is in it, when it has no commits of its own. A branch
/// of the user is never moved.
pub(crate) async fn newest(
    store: &Store,
    vcs: &impl Vcs,
    project: &Project,
    place: &Place,
) -> Result<String, TaskError> {
    let root = Path::new(&project.root_path);
    let branch = match place {
        Place::Folder(name) => return Ok(vcs.begin_in_folder(root, name).await?),
        Place::Branch(branch) => branch,
    };
    let known = store.known_branches(&project.id).await?;
    let known = known.into_iter().find(|b| b.name == branch.name());
    if known.as_ref().is_some_and(|b| b.is_users) {
        return Ok(vcs.open_branch(root, branch).await?);
    }
    let base = known.and_then(|b| PlanBranch::new(&b.base));
    Ok(vcs.catch_up(root, branch, base.as_ref()).await?)
}

/// Brings the commit of a task's folder to its place.
pub(crate) async fn bring(
    vcs: &impl Vcs,
    root: &Path,
    tree: &Worktree,
    place: &Place,
    task_id: &str,
) -> Result<Merged, GitError> {
    match place {
        Place::Branch(branch) => vcs.merge(root, tree, branch).await,
        Place::Folder(name) => vcs.land(root, tree, name, task_id).await,
    }
}

/// Whether the commit of a task got to its place.
pub(crate) async fn is_there(
    vcs: &impl Vcs,
    root: &Path,
    place: &Place,
    task_id: &str,
    commit: &str,
) -> Result<bool, GitError> {
    match place {
        Place::Branch(_) => vcs.is_on_a_branch(root, commit).await,
        Place::Folder(_) => vcs.has_landed(root, task_id, commit).await,
    }
}

/// Why work does not fit, for the user.
pub(crate) fn same_lines(place: &Place, files: &[String]) -> String {
    let files = files.join(", ");
    match place {
        Place::Branch(_) => format!("{SAME_LINES} of {files}."),
        Place::Folder(_) => format!("{SAME_LINES_HERE} of {files}. Nothing was written there."),
    }
}

/// A task that cannot be done inside its paths ends this way: the prompt asks for it.
fn nothing_done(said: &str) -> String {
    if said.is_empty() {
        "Nothing was changed.".to_owned()
    } else {
        format!("Nothing was changed. Claude Code said: {said}")
    }
}

/// Longest first line of a commit that comes from the summary of a session.
const MAX_SUBJECT: usize = 100;

/// What a session is told when the user has rules for git: its summary becomes the message of the commit.
fn told_git_rules(rules: &str) -> String {
    if rules.trim().is_empty() {
        return String::new();
    }
    format!(
        "\n\nThe summary at the end becomes the message of the commit. Begin it with a first line of at most 72 \
         characters, as these rules of the user want it, and then an empty line. What they say about branches, pushing \
         and pull requests is done by Lodestone and not by you:\n\n{}",
        rules.trim()
    )
}

/// The message of a task's commit. With the user's own rules for git, `own` is true and the summary begins with the first line.
pub(crate) fn message(task: &Task, summary: &str, own: bool) -> String {
    if own {
        let (first, rest) = summary
            .trim()
            .split_once('\n')
            .unwrap_or((summary.trim(), ""));
        if !first.is_empty() && first.chars().count() <= MAX_SUBJECT {
            let parts = [first.trim(), rest.trim(), &format!("Task: {}", task.key)];
            let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
            return parts.join("\n\n");
        }
    }
    let title = format!("[lodestone] {}", task.title);
    let parts = [title.as_str(), summary, &format!("Task: {}", task.key)];
    let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join("\n\n")
}

pub(crate) fn listed(lines: &[String]) -> String {
    if lines.is_empty() {
        return "- none".to_owned();
    }
    let lines = lines.iter().map(|l| format!("- {l}"));
    lines.collect::<Vec<_>>().join("\n")
}

fn start_of(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        None => text.to_owned(),
        Some((end, _)) => format!("{}...", text[..end].trim_end()),
    }
}

/// The session that does the work. It has the tools and the settings of the project.
pub(crate) fn work_spec(project: &Project, task: &Task, folder: &Path, prompt: String) -> RunSpec {
    let settings = &project.settings;
    let mut spec = RunSpec::new(folder, prompt);
    let model = || settings.model_for(RunKind::Execute);
    spec.model = Some(task.model.clone().unwrap_or_else(model));
    spec.max_turns = Some(settings.max_turns_for(task.size));
    let mode = settings.execute_permission_mode();
    spec.permission_mode = Some(mode);
    let name = |tool: &String| tool.split('(').next().unwrap_or_default().to_owned();
    spec.tools = settings.allowed_tools.iter().map(name).collect();
    spec.tools.dedup();
    // This mode allows changes inside the folder. Naming the tools too would allow them anywhere.
    let by_mode = |tool: &&String| {
        mode == PermissionMode::AcceptEdits
            && matches!(tool.as_str(), "Edit" | "Write" | "MultiEdit")
    };
    let allowed = settings.allowed_tools.iter().filter(|t| !by_mode(t));
    spec.allowed_tools = allowed.cloned().collect();
    // The guard says the same with a reason, and also finds these inside other commands.
    let git = GIT_FORBIDDEN.iter().map(|c| format!("Bash(git {c}:*)"));
    let own = settings.bash_denylist.iter().map(|p| format!("Bash({p})"));
    spec.disallowed_tools = git.chain(own).collect();
    spec.setting_sources = settings.setting_sources.clone();
    // The user can talk to it, and it can go on after a pause.
    spec.steerable = true;
    spec.persist_session = true;
    spec
}
