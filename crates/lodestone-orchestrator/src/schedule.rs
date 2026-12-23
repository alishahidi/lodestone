//! The scheduler: works on a project's tasks until none is left, one to three at once.
//!
//! What the user wants is the project's status in the database: `running` or `paused`. It is read
//! again before each task starts, and changes only while [`Scheduler`] holds its lock. So a click
//! on "Resume" can never fall between the last look and the end of the work.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use lodestone_budget::{standing, Blocked, Period};
use lodestone_domain::{readiness, Id, Milestone, Project, ProjectStatus, Task, TaskStatus};
use lodestone_git::Vcs;
use lodestone_planner::run::{PlanningError, PlanningEvent};
use lodestone_runner::{Activity, AgentRunner};
use lodestone_store::{Store, StoreError};
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinSet;

use crate::run::{waits_for_review, TaskError, TaskEvent, TaskLoop, TaskStep};
use crate::steer::{goes_on_with_all, why_cancelled};
use crate::stop::Stop;

/// How often a wait looks whether the work has ended.
const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// Most characters a person can say at once about a task, or to its session.
pub(crate) const MAX_FEEDBACK: usize = 4_000;

/// Why a project is paused that was worked on when Lodestone ended.
pub(crate) const CLOSED: &str = "Lodestone was closed while it worked on this project.";

/// How the work on a task goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskProgress {
    /// The attempt, counted from 1.
    pub attempt: i64,
    /// The part of the work.
    pub step: TaskStep,
    /// What Claude Code is doing, when it runs.
    pub activity: Option<Activity>,
}

/// What happens while a project is worked on.
#[derive(Debug, Clone)]
pub enum WorkEvent {
    /// The status of the project or of a task may be another one.
    Changed,
    /// A task is in another part of its work, or does something else.
    Progress {
        /// The task.
        task_id: Id,
        /// How it goes.
        progress: TaskProgress,
    },
}

/// Works on projects, each by itself. Clones share the work.
#[derive(Debug, Clone)]
pub struct Scheduler {
    pub(crate) store: Store,
    pub(crate) desk: Arc<Mutex<Desk>>,
    /// Held while a repository changes, by the tasks and by what a person decides.
    pub(crate) repository: Arc<Mutex<()>>,
}

#[derive(Debug, Default)]
pub(crate) struct Desk {
    /// The projects that are worked on.
    projects: HashMap<Id, Session>,
    /// The tasks whose sessions are ended because their files go back to a checkpoint.
    going_back: HashSet<Id>,
    /// The app is closing: nothing starts any more.
    closing: bool,
}

impl Desk {
    /// True while somebody works on the task, or is about to.
    pub(crate) fn works_on(&self, task: &Task) -> bool {
        let session = self.projects.get(&task.project_id);
        task.status.is_active()
            || self.goes_back(&task.id)
            || session.is_some_and(|s| s.tasks.contains_key(&task.id))
    }

    /// True while the session of a task is ended because its files go back to a checkpoint.
    pub(crate) fn goes_back(&self, task_id: &str) -> bool {
        self.going_back.contains(task_id)
    }

    /// Ends the work on a task for that. Nobody else decides about it until [`Desk::has_ended`].
    pub(crate) fn end_to_go_back(&mut self, task_id: &str, why: &str) {
        self.going_back.insert(task_id.to_owned());
        if let Some(stop) = self.stop_of(task_id) {
            stop.cancel(why.to_owned());
        }
    }

    /// The work on the task has ended, or does not end.
    pub(crate) fn has_ended(&mut self, task_id: &str) {
        self.going_back.remove(task_id);
    }

    /// The way to reach the work on a task, while somebody works on it.
    pub(crate) fn stop_of(&self, task_id: &str) -> Option<&Stop> {
        self.projects.values().find_map(|s| s.tasks.get(task_id))
    }

    /// Lets every task finish its step, then pauses it.
    pub(crate) fn pause_all(&self) {
        for session in self.projects.values() {
            session.tasks.values().for_each(Stop::pause_with_all);
            session.wake.notify_one();
        }
    }

    /// The projects with a task that goes on until it is asked to pause.
    pub(crate) fn can_pause(&self) -> impl Iterator<Item = &str> {
        let goes_on = |s: &Session| s.tasks.values().any(|stop| !stop.is_pausing());
        let projects = self.projects.iter().filter(move |(_, s)| goes_on(s));
        projects.map(|(id, _)| id.as_str())
    }

    /// Makes the work on a project look at the database again, while somebody works on it.
    pub(crate) fn wake(&self, project_id: &str) {
        if let Some(session) = self.projects.get(project_id) {
            session.wake.notify_one();
        }
    }
}

/// The work on one project.
#[derive(Debug, Default)]
struct Session {
    /// Makes it look at the database again.
    wake: Arc<Notify>,
    /// The tasks that are worked on, and the way to stop each.
    tasks: HashMap<Id, Stop>,
}

impl Session {
    fn stop(&self) {
        self.tasks.values().for_each(Stop::ask);
        self.wake.notify_one();
    }
}

/// The tasks to start now.
type Next = Vec<(Id, Stop)>;

impl Scheduler {
    /// One that works on nothing yet.
    pub fn new(store: Store) -> Self {
        Self {
            store,
            desk: Arc::default(),
            repository: Arc::default(),
        }
    }

    /// Starts the work on a project, or goes on with it, and returns at once. `on_event` hears how
    /// it goes. When the project is still worked on, that work goes on as it was started.
    pub async fn start<R: AgentRunner, V: Vcs + 'static>(
        &self,
        tasks: TaskLoop<R, V>,
        project_id: &str,
        on_event: impl Fn(WorkEvent) + Send + Sync + 'static,
    ) -> Result<Project, TaskError> {
        let mut desk = self.desk.lock().await;
        if desk.closing {
            return Err(TaskError::NotReady("Lodestone is closing.".into()));
        }
        if self
            .store
            .get_project(project_id)
            .await?
            .trusted_at
            .is_none()
        {
            return Err(TaskError::NotTrusted);
        }
        let all = self.store.list_tasks(project_id).await?;
        if all.iter().all(|t| t.status.is_terminal()) {
            let why = "This project has no task left to do.";
            return Err(TaskError::NotReady(why.into()));
        }
        self.budget(project_id)
            .await?
            .map_err(PlanningError::from)?;
        let project = self.set(project_id, ProjectStatus::Running, None).await?;
        if !desk.projects.contains_key(project_id) {
            self.resume_when_nothing_else_runs(&project).await?;
        }
        if let Some(session) = desk.projects.get(project_id) {
            session.wake.notify_one();
            return Ok(project);
        }
        let session = Session::default();
        let wake = Arc::clone(&session.wake);
        desk.projects.insert(project.id.clone(), session);
        let work = Work {
            scheduler: self.clone(),
            project_id: project.id.clone(),
            tasks: Arc::new(tasks.sharing(Arc::clone(&self.repository))),
            on_event: Arc::new(on_event),
        };
        tokio::spawn(work.run(wake));
        Ok(project)
    }

    /// When a project has nothing to start but what is paused, that goes on: nothing else can be meant.
    async fn resume_when_nothing_else_runs(&self, project: &Project) -> Result<(), StoreError> {
        let (tasks, milestones) = self.refresh(&project.id).await?;
        if !readiness::next_tasks(&tasks, &milestones, &[], 1).is_empty() {
            return Ok(());
        }
        for task in tasks.iter().filter(|t| t.status == TaskStatus::Paused) {
            self.resume(task).await?;
        }
        Ok(())
    }

    /// Starts no other task of the project. Those that run finish.
    pub async fn pause(&self, project_id: &str) -> Result<Project, StoreError> {
        let desk = self.desk.lock().await;
        let project = self.pause_now(project_id, None).await?;
        if let Some(session) = desk.projects.get(project_id) {
            session.wake.notify_one();
        }
        Ok(project)
    }

    /// Like [`Scheduler::pause`], and stops the tasks that run. They are ready again, and their
    /// work so far is kept in git.
    pub async fn stop(&self, project_id: &str) -> Result<Project, StoreError> {
        let desk = self.desk.lock().await;
        let paused = self.pause_now(project_id, None).await;
        if let Some(session) = desk.projects.get(project_id) {
            session.stop();
        }
        paused
    }

    /// Makes a task ready again that needed a person, with all its attempts. What the person says
    /// about it goes into the next prompts. It may be ready already. Then only the words change when it
    /// is to go on in its folder, where it was paused or went back to: they come to that session.
    pub async fn retry(&self, task_id: &str, feedback: &str) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        use TaskStatus::*;
        if desk.works_on(&task) {
            let why = format!("{} is worked on already.", task.key);
            return Err(TaskError::NotReady(why));
        }
        if !matches!(task.status, NeedsHuman | Failed | Blocked | Ready) {
            let why = format!("{} cannot be tried again: it is {}.", task.key, task.status);
            return Err(TaskError::NotReady(why));
        }
        let feedback = Some(feedback.trim()).filter(|words| !words.is_empty());
        if feedback.is_some_and(|words| words.chars().count() > MAX_FEEDBACK) {
            let why = format!("Use at most {MAX_FEEDBACK} characters.");
            return Err(TaskError::NotReady(why));
        }
        if task.status == Ready && self.store.is_to_go_on(task_id).await? {
            if let Some(words) = feedback {
                self.store.add_message_for_later(task_id, words).await?;
            }
            return Ok(task);
        }
        // What was said to the sessions so far comes first: the newest words count.
        let messages = self.store.list_messages(task_id).await?;
        let mut words: Vec<&str> = messages.iter().map(|m| m.text.as_str()).collect();
        words.extend(why_cancelled(&task));
        words.extend(feedback);
        let words = Some(words.join("\n\n")).filter(|words| !words.is_empty());
        self.store.reset_task_attempts(task_id).await?;
        self.store
            .set_task_feedback(task_id, words.as_deref())
            .await?;
        self.store.forget_messages(task_id).await?;
        self.store.forget_going_on(task_id).await?;
        // Work that only waits for its review goes on there. With new words it is done again.
        let waits = task
            .status_reason
            .clone()
            .filter(|_| waits_for_review(&task));
        let said = feedback.map(|words| format!("You said: {words}")).or(waits);
        Ok(self
            .store
            .set_task_status(task_id, Ready, said.as_deref())
            .await?)
    }

    /// Waits until nothing works on the project, at most `limit`. False when something still does.
    pub async fn wait(&self, project_id: &str, limit: Duration) -> bool {
        self.wait_until(limit, |desk| !desk.projects.contains_key(project_id))
            .await
    }

    /// Stops the work on every project, starts nothing any more, and waits at most `limit`. False
    /// when something still went on then.
    pub async fn shut_down(&self, limit: Duration) -> bool {
        let mut desk = self.desk.lock().await;
        desk.closing = true;
        desk.projects.values().for_each(Session::stop);
        drop(desk);
        self.wait_until(limit, |desk| desk.projects.is_empty())
            .await
    }

    pub(crate) async fn wait_until(&self, limit: Duration, is_so: impl Fn(&Desk) -> bool) -> bool {
        let wait = async {
            while !is_so(&*self.desk.lock().await) {
                tokio::time::sleep(LOOK_AGAIN).await;
            }
        };
        tokio::time::timeout(limit, wait).await.is_ok()
    }

    async fn set(
        &self,
        project_id: &str,
        to: ProjectStatus,
        reason: Option<&str>,
    ) -> Result<Project, StoreError> {
        self.store.set_project_status(project_id, to, reason).await
    }

    /// Whether the budget lets another task of the project start.
    async fn budget(&self, project_id: &str) -> Result<Result<(), Blocked>, StoreError> {
        let standing = standing(&self.store, project_id, None, Period::now()).await?;
        Ok(standing.may_start())
    }

    /// Pauses a project that runs, and leaves any other as it is: the first reason counts.
    pub(crate) async fn pause_now(
        &self,
        project_id: &str,
        reason: Option<&str>,
    ) -> Result<Project, StoreError> {
        let project = self.store.get_project(project_id).await?;
        if project.status != ProjectStatus::Running {
            return Ok(project);
        }
        self.set(project_id, ProjectStatus::Paused, reason).await
    }

    /// Gives every task and milestone the status it has because of the others.
    async fn refresh(&self, project_id: &str) -> Result<(Vec<Task>, Vec<Milestone>), StoreError> {
        let tasks = self.store.list_tasks_to_start(project_id).await?;
        let milestones = self.store.list_milestones(project_id).await?;
        for (id, to) in readiness::readiness_updates(&tasks, &milestones) {
            self.store.set_task_status(&id, to, None).await?;
        }
        for milestone in &milestones {
            let now = readiness::milestone_status(&milestone.id, &tasks);
            if now != milestone.status {
                self.store.set_milestone_status(&milestone.id, now).await?;
            }
        }
        Ok((tasks, milestones))
    }

    /// After a person decided about a task: lets the others follow. `before` are the project's
    /// tasks as they were. Starts nothing that is paused.
    pub(crate) async fn settle(
        &self,
        desk: &Desk,
        project_id: &str,
        before: &[Task],
    ) -> Result<(), StoreError> {
        let (tasks, _) = self.refresh(project_id).await?;
        if let Some(session) = desk.projects.get(project_id) {
            session.wake.notify_one();
            return Ok(());
        }
        let project = self.store.get_project(project_id).await?;
        if project.status != ProjectStatus::Paused {
            return Ok(());
        }
        if readiness::all_finished(&tasks) {
            self.set(project_id, ProjectStatus::Completed, None).await?;
        } else if project.status_reason == waits_for_you(before) {
            // It is not true any more. Another reason, such as a missing sign-in, still is.
            let reason = waits_for_you(&tasks);
            self.set(project_id, ProjectStatus::Paused, reason.as_deref())
                .await?;
        }
        Ok(())
    }

    /// Looks what to do now. `None` when the work on the project has ended.
    async fn look(&self, project_id: &str) -> Result<Option<Next>, StoreError> {
        let mut desk = self.desk.lock().await;
        if desk.closing {
            self.pause_now(project_id, Some(CLOSED)).await?;
        }
        let (mut tasks, milestones) = self.refresh(project_id).await?;
        let project = self.store.get_project(project_id).await?;
        if project.status == ProjectStatus::Running {
            let goes_on = |t: &&mut Task| goes_on_with_all(t) && !desk.goes_back(&t.id);
            for task in tasks.iter_mut().filter(goes_on) {
                *task = self.resume(task).await?;
            }
        }
        // Tasks that run go on until they are done, or until the limit itself is reached.
        if !readiness::all_finished(&tasks) {
            if let Err(why) = self.budget(project_id).await? {
                self.pause_now(project_id, Some(&why.to_string())).await?;
            }
        }
        let project = self.store.get_project(project_id).await?;
        let Some(session) = desk.projects.get_mut(project_id) else {
            return Ok(None);
        };
        let mut next = Next::new();
        if project.status == ProjectStatus::Running {
            let running: Vec<Id> = session.tasks.keys().cloned().collect();
            let places = usize::from(project.settings.effective_concurrency());
            for task in readiness::next_tasks(&tasks, &milestones, &running, places) {
                next.push((task.id.clone(), Stop::default()));
            }
            session.tasks.extend(next.iter().cloned());
        }
        if !session.tasks.is_empty() {
            return Ok(Some(next));
        }
        if readiness::all_finished(&tasks) {
            self.set(project_id, ProjectStatus::Completed, None).await?;
        } else {
            self.pause_now(project_id, Some(&what_is_left(&tasks)))
                .await?;
        }
        desk.projects.remove(project_id);
        Ok(None)
    }

    /// Takes note that the work on a task has ended, and why, when it was not the task's fault.
    async fn note_end(
        &self,
        project_id: &str,
        task_id: &str,
        trouble: Option<TaskError>,
    ) -> Result<(), StoreError> {
        let mut desk = self.desk.lock().await;
        let session = desk.projects.get_mut(project_id);
        let stop = session.and_then(|s| s.tasks.remove(task_id));
        let Some(trouble) = trouble.filter(|_| !stop.is_some_and(|s| s.is_asked())) else {
            return Ok(());
        };
        let reason = trouble.to_string();
        if let TaskError::NotReady(_) = trouble {
            // Only this task cannot start. The others can.
            let to = TaskStatus::Blocked;
            self.store
                .set_task_status(task_id, to, Some(&reason))
                .await?;
            return Ok(());
        }
        if let TaskError::Run(PlanningError::Budget(_)) = trouble {
            // The budget is asked again before the next task. The limit may be another one now.
            return Ok(());
        }
        // The next task would meet the same: no sign-in, no connection, no working git.
        self.pause_now(project_id, Some(&reason)).await?;
        Ok(())
    }
}

/// Why the work ends although tasks are left.
fn what_is_left(tasks: &[Task]) -> String {
    let is_here = |id: &Id| tasks.iter().any(|t| t.id == *id);
    let mut left = tasks.iter().filter(|t| !t.status.is_terminal());
    let others = left.any(|t| !t.depends_on.iter().all(is_here));
    waits_for_you(tasks).unwrap_or_else(|| match others {
        true => "What is left waits for tasks of other projects.".into(),
        false => "The tasks that are left wait for each other.".into(),
    })
}

/// The tasks that go on only when a person says so, in words.
fn waits_for_you(tasks: &[Task]) -> Option<String> {
    use TaskStatus::*;
    let named = |statuses: &[TaskStatus], one: &str, more: &str| {
        let those = tasks.iter().filter(|t| statuses.contains(&t.status));
        let keys: Vec<&str> = those.map(|t| t.key.as_str()).collect();
        let (last, others) = keys.split_last()?;
        Some(if others.is_empty() {
            format!("{last} {one}.")
        } else {
            format!("{} and {last} {more}.", others.join(", "))
        })
    };
    let needs = named(&[NeedsHuman, Failed, Blocked], "needs you", "need you");
    let said: Vec<String> = needs
        .into_iter()
        .chain(named(&[Paused], "is paused", "are paused"))
        .collect();
    Some(said.join(" ")).filter(|s| !s.is_empty())
}

/// The work on one project, from its start until nothing is left to do.
struct Work<R, V> {
    scheduler: Scheduler,
    project_id: Id,
    tasks: Arc<TaskLoop<R, V>>,
    on_event: Arc<dyn Fn(WorkEvent) + Send + Sync>,
}

impl<R: AgentRunner, V: Vcs + 'static> Work<R, V> {
    async fn run(self, wake: Arc<Notify>) {
        let mut running = JoinSet::new();
        if let Err(e) = self.go_on(&wake, &mut running).await {
            // The database failed, or the project was deleted.
            tracing::error!(project_id = self.project_id, error = %e, "the work on a project ended");
            let mut desk = self.scheduler.desk.lock().await;
            if let Some(session) = desk.projects.get(&self.project_id) {
                session.stop();
            }
            drop(desk);
            while running.join_next().await.is_some() {}
            desk = self.scheduler.desk.lock().await;
            desk.projects.remove(&self.project_id);
        }
        (self.on_event)(WorkEvent::Changed);
    }

    async fn go_on(
        &self,
        wake: &Notify,
        running: &mut JoinSet<Result<Task, TaskError>>,
    ) -> Result<(), StoreError> {
        let mut ids: HashMap<tokio::task::Id, Id> = HashMap::new();
        while let Some(next) = self.scheduler.look(&self.project_id).await? {
            for (id, stop) in next {
                let handle = running.spawn(self.task(id.clone(), stop));
                ids.insert(handle.id(), id);
            }
            (self.on_event)(WorkEvent::Changed);
            let (key, ended) = tokio::select! {
                Some(ended) = running.join_next_with_id() => match ended {
                    Ok((key, result)) => (key, Ok(result)),
                    Err(e) => (e.id(), Err(e)),
                },
                () = wake.notified() => continue,
            };
            let id = ids.remove(&key).unwrap_or_default();
            let trouble = match ended {
                Ok(result) => result.err(),
                Err(e) => Some(self.broken_down(&id, &e.to_string()).await?),
            };
            self.scheduler
                .note_end(&self.project_id, &id, trouble)
                .await?;
        }
        Ok(())
    }

    /// A fault in Lodestone itself. The task must not stay as if somebody worked on it.
    async fn broken_down(&self, task_id: &str, what: &str) -> Result<TaskError, StoreError> {
        tracing::error!(task_id, what, "the work on a task broke down");
        let store = &self.scheduler.store;
        let trouble = TaskError::Broken;
        if store.get_task(task_id).await?.status.is_active() {
            let (to, reason) = (TaskStatus::Ready, trouble.to_string());
            store.set_task_status(task_id, to, Some(&reason)).await?;
        }
        Ok(trouble)
    }

    /// Works on one task and passes on how it goes.
    fn task(
        &self,
        task_id: Id,
        stop: Stop,
    ) -> impl std::future::Future<Output = Result<Task, TaskError>> + Send + 'static {
        let (tasks, tell) = (Arc::clone(&self.tasks), Arc::clone(&self.on_event));
        async move {
            let mut progress = TaskProgress {
                attempt: 1,
                step: TaskStep::Preparing,
                activity: None,
            };
            let on_event = |event| {
                match event {
                    TaskEvent::Step(step, attempt) => {
                        progress = TaskProgress {
                            attempt,
                            step,
                            activity: None,
                        };
                    }
                    TaskEvent::Run(PlanningEvent::Started { .. }) => {
                        progress.activity = Some(Activity::Thinking);
                    }
                    TaskEvent::Run(PlanningEvent::Doing(activity)) => {
                        progress.activity = Some(activity);
                    }
                    TaskEvent::Run(
                        PlanningEvent::Step(_)
                        | PlanningEvent::Heard(_)
                        | PlanningEvent::Circles { .. },
                    ) => return,
                }
                tell(WorkEvent::Progress {
                    task_id: task_id.clone(),
                    progress: progress.clone(),
                });
            };
            tasks.run(&task_id, &stop, on_event).await
        }
    }
}
