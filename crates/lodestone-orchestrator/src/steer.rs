//! What the user does while a session works on a task.

use lodestone_domain::{Id, ProjectStatus, Task, TaskMessage, TaskStatus};
use lodestone_runner::Message;
use lodestone_store::StoreError;

use crate::run::TaskError;
use crate::schedule::{Scheduler, MAX_FEEDBACK};
use crate::stop::Stop;

/// How the reason begins of a task that was resumed and did not go on yet. While a task is ready with
/// it, its session goes on in its folder.
pub(crate) const RESUMED: &str = "It goes on where it was paused";

/// True for a task that was resumed and whose session did not go on yet.
pub(crate) fn is_resumed(task: &Task) -> bool {
    let reason = task.status_reason.as_deref();
    task.status == TaskStatus::Ready && reason.is_some_and(|r| r.starts_with(RESUMED))
}

/// Why a project is paused together with all others.
const ALL_PAUSED: &str = "You paused everything.";
/// Why a task is paused that goes on by itself as soon as its project does.
pub(crate) const PAUSED_WITH_ALL: &str = "It was paused with everything else.";

/// True for a task that goes on as soon as its project does.
pub(crate) fn goes_on_with_all(task: &Task) -> bool {
    task.status == TaskStatus::Paused && task.status_reason.as_deref() == Some(PAUSED_WITH_ALL)
}

/// How the reason begins of a task that the user cancelled.
const CANCELLED: &str = "You cancelled it";

fn cancelled(why: &str) -> String {
    match why {
        "" => format!("{CANCELLED}."),
        why => format!("{CANCELLED}: {why}"),
    }
}

/// What the user said when they cancelled this task.
pub(crate) fn why_cancelled(task: &Task) -> Option<&str> {
    let reason = task.status_reason.as_deref()?;
    reason.strip_prefix(CANCELLED)?.strip_prefix(": ")
}

fn goes_back(task: &Task) -> TaskError {
    TaskError::NotReady(format!(
        "{} goes back to a checkpoint, and its session is ended for that.",
        task.key
    ))
}

impl Scheduler {
    /// Pauses every project that runs, and each task after its step. Gives how many projects.
    pub async fn pause_all(&self) -> Result<usize, StoreError> {
        let desk = self.desk.lock().await;
        let running = ProjectStatus::Running;
        let projects = self.store.list_projects_by_status(running).await?;
        for project in &projects {
            self.pause_now(&project.id, Some(ALL_PAUSED)).await?;
        }
        desk.pause_all();
        Ok(projects.len())
    }

    /// The projects that only [`Scheduler::pause_all`] paused. Starting one goes on with its tasks.
    pub async fn paused_with_all(&self) -> Result<Vec<Id>, StoreError> {
        let paused = ProjectStatus::Paused;
        let mut projects = self.store.list_projects_by_status(paused).await?;
        projects.retain(|p| p.status_reason.as_deref() == Some(ALL_PAUSED));
        Ok(projects.into_iter().map(|p| p.id).collect())
    }

    /// Ends the work on a task at once. It needs a person then, with what they say here as the reason.
    /// Its folder stays, to look at. A task that is done in the last moment stays done.
    pub async fn cancel_task(&self, task_id: &str, why: &str) -> Result<(), TaskError> {
        let why = why.trim();
        if why.chars().count() > MAX_FEEDBACK {
            let why = format!("Use at most {MAX_FEEDBACK} characters.");
            return Err(TaskError::NotReady(why));
        }
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        if desk.goes_back(task_id) {
            return Err(goes_back(&task));
        }
        let reason = cancelled(why);
        if let Some(stop) = desk.stop_of(task_id) {
            stop.cancel(reason);
            return Ok(());
        }
        if task.status != TaskStatus::Paused {
            let why = format!("{} cannot be cancelled: it is {}.", task.key, task.status);
            return Err(TaskError::NotReady(why));
        }
        let before = self.store.list_tasks(&task.project_id).await?;
        let to = TaskStatus::NeedsHuman;
        self.store
            .set_task_status(task_id, to, Some(&reason))
            .await?;
        self.settle(&desk, &task.project_id, &before).await?;
        Ok(())
    }

    /// Pauses a task: the step that runs now finishes, then its session stops. When its work is done
    /// by then, it is checked as usual.
    pub async fn pause_task(&self, task_id: &str) -> Result<(), TaskError> {
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        match desk.stop_of(task_id) {
            Some(stop) if task.status == TaskStatus::InProgress => {
                stop.pause();
                Ok(())
            }
            _ => {
                let why = format!("{} cannot be paused: it is {}.", task.key, task.status);
                Err(TaskError::NotReady(why))
            }
        }
    }

    /// True while a task was asked to pause and still finishes its step.
    pub async fn is_pausing(&self, task_id: &str) -> bool {
        let desk = self.desk.lock().await;
        desk.stop_of(task_id).is_some_and(Stop::is_pausing)
    }

    /// Makes a paused task ready to go on where it was. Its project has to run for it to start.
    pub async fn resume_task(&self, task_id: &str) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        if desk.goes_back(task_id) {
            return Err(goes_back(&task));
        }
        if task.status != TaskStatus::Paused {
            let why = format!("{} is not paused: it is {}.", task.key, task.status);
            return Err(TaskError::NotReady(why));
        }
        let task = self.resume(&task).await?;
        desk.wake(&task.project_id);
        Ok(task)
    }

    /// Makes a paused task ready.
    pub(crate) async fn resume(&self, task: &Task) -> Result<Task, StoreError> {
        let reason = format!("{RESUMED}.");
        let ready = self
            .store
            .set_task_status(&task.id, TaskStatus::Ready, Some(&reason));
        ready.await
    }

    /// Says something to the session that works on a task. It reads it after the step that runs now. The
    /// next sessions of the task are told it too.
    pub async fn say(&self, task_id: &str, text: &str) -> Result<TaskMessage, TaskError> {
        let refuse = |why: String| Err(TaskError::NotReady(why));
        let text = text.trim();
        if text.is_empty() {
            return refuse("Write a message first.".into());
        }
        if text.chars().count() > MAX_FEEDBACK {
            return refuse(format!("Use at most {MAX_FEEDBACK} characters."));
        }
        let desk = self.desk.lock().await;
        let kept = self.store.add_message(task_id, text).await?;
        if let Some(stop) = desk.stop_of(task_id) {
            stop.say(Message {
                id: kept.id.clone(),
                text: kept.text.clone(),
            });
        }
        Ok(kept)
    }
}
