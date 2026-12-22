//! What the user does while a session works on a task.

use lodestone_domain::TaskMessage;
use lodestone_runner::Message;

use crate::run::TaskError;
use crate::schedule::{Scheduler, MAX_FEEDBACK};

impl Scheduler {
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
