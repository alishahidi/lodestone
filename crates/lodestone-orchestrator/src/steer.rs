//! What the user does while a session works on a task.

use lodestone_domain::{Task, TaskMessage, TaskStatus};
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

impl Scheduler {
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
