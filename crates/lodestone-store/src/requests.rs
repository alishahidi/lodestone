//! Requests that become one task at once, without a plan.

use lodestone_domain::{keys, AttachedTo, BranchChoice, Task, TaskSize, TaskWay};

use crate::attached::{give_files, take_files_back};
use crate::branches::note_branch;
use crate::milestones::{insert_milestone, next_order};
use crate::tasks::insert_task;
use crate::{new_id, now_ms, NewMilestone, NewTask, Store, StoreError, StoreResult};

/// Most characters of a title that is made of a request.
const MAX_TITLE: usize = 80;

/// The first line of a request that says something, as a title.
fn title_of(request: &str) -> String {
    let first = request.lines().map(str::trim).find(|l| !l.is_empty());
    let first = first.unwrap_or_default();
    match first.char_indices().nth(MAX_TITLE) {
        None => first.to_owned(),
        Some((end, _)) => format!("{}...", first[..end].trim_end()),
    }
}

impl Store {
    /// Makes one task of a request, on a branch of its own beside every plan of the project.
    pub async fn add_request(
        &self,
        project_id: &str,
        request: &str,
        way: TaskWay,
    ) -> StoreResult<Task> {
        self.add_request_on(project_id, request, way, None).await
    }

    /// Makes one task of a request for the branch that was chosen: its work comes into the user's folder there. Without one, as [`Store::add_request`].
    pub async fn add_request_on(
        &self,
        project_id: &str,
        request: &str,
        way: TaskWay,
        branch: Option<&BranchChoice>,
    ) -> StoreResult<Task> {
        let request = request.trim();
        if request.is_empty() {
            let why = "Write what you want to build or change first.";
            return Err(StoreError::Invalid(why.into()));
        }
        let title = title_of(request);
        let is_whole = title == request;
        let mut tx = self.begin_write().await?;
        if let Some(branch) = branch {
            note_branch(&mut tx, project_id, branch).await?;
        }
        let milestone = NewMilestone {
            project_id: project_id.into(),
            title: title.clone(),
            goal: "A request of its own, without a plan.".into(),
            order: next_order(&mut tx, project_id).await?,
            branch: Some(
                branch.map_or_else(|| keys::branch_for(request, &new_id()), |b| b.name.clone()),
            ),
            in_folder: branch.is_some(),
            plan: branch.map(|_| new_id()),
            ..Default::default()
        };
        let size = match way.is_quick() {
            true => TaskSize::S,
            false => TaskSize::M,
        };
        let task = NewTask {
            project_id: project_id.into(),
            milestone_id: Some(insert_milestone(&mut tx, &milestone, now_ms()).await?),
            description: if is_whole {
                String::new()
            } else {
                request.into()
            },
            title,
            size: Some(size),
            way,
            scope_paths: vec!["**".into()],
            acceptance_criteria: vec!["It does what the request says, and nothing else.".into()],
            ..Default::default()
        };
        let id = insert_task(&mut tx, &task).await?;
        let to = AttachedTo::Project(project_id.into());
        give_files(&mut tx, &to, &[(id.clone(), request.to_owned())]).await?;
        // A plan that is still being made needs them too.
        sqlx::query!(
            "UPDATE attached_files SET given = 0
             WHERE id IN (SELECT file_id FROM task_files WHERE task_id = ?)
               AND EXISTS (SELECT 1 FROM plan_drafts WHERE project_id = ? AND approved_at IS NULL)",
            id,
            project_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.has_work_again(project_id).await?;
        self.get_task(&id).await
    }

    /// Takes back a request whose work could not start, with its milestone.
    pub async fn take_back_request(&self, task: &Task) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        take_files_back(&mut tx, &task.id).await?;
        sqlx::query!(
            "DELETE FROM tasks WHERE id = ? AND status IN ('todo', 'ready')",
            task.id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM milestones WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM tasks WHERE milestone_id = ?1)",
            task.milestone_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The project works on this task and starts no other: for a project that nobody works on.
    pub async fn choose_only(&self, task: &Task) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "DELETE FROM chosen_tasks WHERE project_id = ?",
            task.project_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO chosen_tasks (task_id, project_id) VALUES (?, ?)",
            task.id,
            task.project_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
