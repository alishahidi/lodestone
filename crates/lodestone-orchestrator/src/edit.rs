//! What a person changes about the tasks themselves, while nobody works on them.

use lodestone_domain::Task;
use lodestone_store::{NewTask, TaskPatch};

use crate::run::TaskError;
use crate::schedule::{Desk, Scheduler};

/// Refuses a task that somebody works on, or is about to.
fn undisturbed(desk: &Desk, task: &Task) -> Result<(), TaskError> {
    if desk.works_on(task) {
        let why = format!("{} is being worked on. Pause or cancel it first.", task.key);
        return Err(TaskError::NotReady(why));
    }
    Ok(())
}

impl Scheduler {
    /// Changes a task. What it needs may be something else then, so the others follow.
    pub async fn edit_task(&self, task_id: &str, patch: &TaskPatch) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        undisturbed(&desk, &task)?;
        let before = self.store.list_tasks(&task.project_id).await?;
        self.store.update_task(task_id, patch).await?;
        self.settle(&desk, &task.project_id, &before).await?;
        Ok(self.store.get_task(task_id).await?)
    }

    /// Adds a task that a person wrote. A project that is worked on takes it by itself.
    pub async fn add_task(&self, new: &NewTask) -> Result<Task, TaskError> {
        let desk = self.desk.lock().await;
        let before = self.store.list_tasks(&new.project_id).await?;
        let task = self.store.add_own_task(new).await?;
        self.settle(&desk, &new.project_id, &before).await?;
        Ok(self.store.get_task(&task.id).await?)
    }

    /// Deletes a task on which nobody has worked yet: there is nothing of it to lose.
    pub async fn delete_task(&self, task_id: &str) -> Result<(), TaskError> {
        let desk = self.desk.lock().await;
        let task = self.store.get_task(task_id).await?;
        undisturbed(&desk, &task)?;
        let before = self.store.list_tasks(&task.project_id).await?;
        self.wake_waiting(&desk, task_id).await?;
        self.store.delete_new_task(&task).await?;
        self.settle(&desk, &task.project_id, &before).await?;
        Ok(())
    }
}
