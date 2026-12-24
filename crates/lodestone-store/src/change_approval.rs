//! Turns an approved change set into one task in each project that changes.

use std::collections::HashMap;

use lodestone_domain::{
    branches, AttachedTo, BranchSettings, ChangeSet, ChangeSetState, PartPlan, ProjectSettings,
    ProjectStatus,
};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::attached::give_files;
use crate::change_sets::{places_by_links, places_of, require_open, set_places, touched};
use crate::events::{event_kinds, insert_event, NewEvent};
use crate::milestones::{insert_milestone, next_order};
use crate::tasks::{insert_task, replace_dependencies};
use crate::{new_id, now_ms, NewMilestone, NewTask, Store, StoreError, StoreResult};

fn invalid<T>(why: &str) -> StoreResult<T> {
    Err(StoreError::Invalid(why.into()))
}

impl Store {
    /// Creates the tasks of a planned change set, one in each project that changes, each on a branch with the same name.
    /// All of them or none. A task needs those of the parts it waits for, also in other projects. `seen` is the version
    /// that the user looked at: another one is refused. When the links changed since then, the new order is kept, and the
    /// user has to look at it first.
    pub async fn approve_change_set(&self, id: &str, seen: i64) -> StoreResult<ChangeSet> {
        let mut tx = self.begin_write().await?;
        let change = require_open(&mut tx, id).await?;
        if change.state != ChangeSetState::Planned {
            return invalid("This change set is not planned yet.");
        }
        if change.version != seen {
            return invalid(
                "The change set is another one now. Look at it again, then approve it.",
            );
        }
        let places = places_by_links(&mut tx, &change).await?;
        if places.is_empty() {
            return invalid("No project changes, so there is nothing to approve.");
        }
        if places != places_of(&change) {
            set_places(&mut tx, &change, &places).await?;
            touched(&mut tx, id).await?;
            tx.commit().await?;
            return invalid(
                "The links between these projects changed, and the order with them. Look at it again, then approve it.",
            );
        }
        let project_ids = insert_tasks(&mut tx, &change).await?;
        hold_back(&mut tx, id).await?;
        let now = now_ms();
        sqlx::query!(
            "UPDATE change_sets SET approved_at = ?, problem = NULL WHERE id = ?",
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        let change = touched(&mut tx, id).await?;
        tx.commit().await?;
        for project_id in &project_ids {
            self.has_work_again(project_id).await?;
        }
        Ok(change)
    }

    /// A project whose work was all done has something to do again.
    pub(crate) async fn has_work_again(&self, project_id: &str) -> StoreResult<()> {
        if self.get_project(project_id).await?.status == ProjectStatus::Completed {
            self.set_project_status(project_id, ProjectStatus::Draft, None)
                .await?;
        }
        Ok(())
    }
}

/// Approving starts nothing: a project that is at work on everything leaves its new task alone until the user starts it.
async fn hold_back(tx: &mut SqliteConnection, change_id: &str) -> StoreResult<()> {
    sqlx::query!(
        "INSERT INTO held_tasks (task_id, project_id)
         SELECT c.task_id, c.project_id FROM change_set_parts c JOIN projects p ON p.id = c.project_id
         WHERE c.change_set_id = ? AND c.task_id IS NOT NULL AND p.status = 'running'",
        change_id
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Adds the tasks, then what they wait for. Gives the projects that have one.
async fn insert_tasks(tx: &mut SqliteConnection, change: &ChangeSet) -> StoreResult<Vec<String>> {
    let branch = shared_branch(tx, change).await?;
    let parts = change
        .parts
        .iter()
        .filter_map(|p| Some((p, p.plan.as_ref()?)));
    let mut tasks: HashMap<&str, String> = HashMap::new();
    let mut projects = Vec::new();
    let mut told = Vec::new();
    for (part, plan) in parts {
        let task_id = insert_part(tx, change, &part.project_id, plan, &branch).await?;
        // The parts stand in their order, so what this one waits for is there already.
        let needs = part
            .waits_for
            .iter()
            .filter_map(|id| tasks.get(id.as_str()));
        let needs: Vec<String> = needs.cloned().collect();
        replace_dependencies(tx, &task_id, &needs).await?;
        let words = [plan.title.as_str(), &plan.description].join("\n");
        let words = words + &plan.acceptance_criteria.join("\n");
        told.push((task_id.clone(), words));
        tasks.insert(&part.project_id, task_id);
        projects.push(part.project_id.clone());
    }
    give_files(tx, &AttachedTo::Change(change.id.clone()), &told).await?;
    Ok(projects)
}

/// The name of the branch, the same in every project: by the pattern of the projects when they agree on one.
async fn shared_branch(tx: &mut SqliteConnection, change: &ChangeSet) -> StoreResult<String> {
    let mut patterns = Vec::new();
    for part in change.parts.iter().filter(|p| p.plan.is_some()) {
        let settings = sqlx::query_scalar!(
            "SELECT settings FROM projects WHERE id = ?",
            part.project_id
        );
        let settings = settings.fetch_one(&mut *tx).await?;
        let settings: ProjectSettings = serde_json::from_str(&settings).unwrap_or_default();
        patterns.push(settings.branches.pattern);
    }
    patterns.dedup();
    let pattern = match patterns.as_slice() {
        [one] => one.clone(),
        _ => BranchSettings::default().pattern,
    };
    let id = new_id();
    let end = id[id.len().saturating_sub(4)..].to_ascii_lowercase();
    Ok(format!(
        "{}-{end}",
        branches::name_from(&pattern, &change.title, "all")
    ))
}

/// One part as a milestone with one task, behind what its project has already.
async fn insert_part(
    tx: &mut SqliteConnection,
    change: &ChangeSet,
    project_id: &str,
    plan: &PartPlan,
    branch: &str,
) -> StoreResult<String> {
    let milestone = NewMilestone {
        project_id: project_id.into(),
        title: change.title.clone(),
        goal: "One part of a change in several projects.".into(),
        order: next_order(tx, project_id).await?,
        branch: Some(branch.into()),
        ..Default::default()
    };
    let milestone_id = insert_milestone(tx, &milestone, now_ms()).await?;
    let task = NewTask {
        project_id: project_id.into(),
        milestone_id: Some(milestone_id),
        title: plan.title.clone(),
        description: plan.description_with(&change.title, &change.contract),
        tags: plan.tags.clone(),
        size: Some(plan.size),
        scope_paths: plan.scope_paths.clone(),
        context_files: plan.context_files.clone(),
        acceptance_criteria: plan.acceptance_criteria.clone(),
        token_estimate: plan.token_estimate,
        ..Default::default()
    };
    let task_id = insert_task(tx, &task).await?;
    sqlx::query!(
        "UPDATE change_set_parts SET task_id = ? WHERE change_set_id = ? AND project_id = ?",
        task_id,
        change.id,
        project_id
    )
    .execute(&mut *tx)
    .await?;
    let payload = json!({ "milestones": 1, "tasks": 1, "change_set": change.title });
    let event = NewEvent::new(event_kinds::PLAN_APPROVED, Some(project_id), None, payload);
    insert_event(tx, &event).await?;
    Ok(task_id)
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{ChangeSetState, ProjectStatus, TaskStatus};

    use crate::change_sets::testing::{waits, Three};
    use crate::{StoreError, StoreResult};

    fn refused<T: std::fmt::Debug>(result: StoreResult<T>) -> String {
        match result {
            Err(StoreError::Invalid(why)) => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[tokio::test]
    async fn an_approved_change_set_has_a_task_in_each_project() {
        let t = Three::new().await;
        let store = &t.s.store;
        // The project has a task of its own, and it is done.
        let old = t.s.task(&t.lib, "Old").await;
        store
            .set_task_status(&old, TaskStatus::Skipped, None)
            .await
            .unwrap();
        store
            .set_project_status(&t.lib, ProjectStatus::Running, None)
            .await
            .unwrap();
        store
            .set_project_status(&t.lib, ProjectStatus::Completed, None)
            .await
            .unwrap();
        let planned = t.planned().await;
        for id in t.all() {
            let new = store
                .list_tasks(&id)
                .await
                .unwrap()
                .into_iter()
                .filter(|task| task.id != old);
            assert_eq!(new.count(), 0);
        }

        let change = store
            .approve_change_set(&planned.id, planned.version)
            .await
            .unwrap();
        assert_eq!(change.state, ChangeSetState::Approved);
        let keys: Vec<_> = change
            .parts
            .iter()
            .map(|p| p.task.as_ref().unwrap().key.as_str())
            .collect();
        assert_eq!(keys, ["SHA-2", "WEB-1", "BIL-1"]);
        let mut branches = Vec::new();
        for part in &change.parts {
            let task = store
                .get_task(&part.task.as_ref().unwrap().id)
                .await
                .unwrap();
            assert_eq!(task.project_id, part.project_id);
            assert_eq!(
                (task.title.as_str(), task.token_estimate),
                ("Rename the field", 60_000)
            );
            assert_eq!(
                (task.scope_paths.as_slice(), task.tags.as_slice()),
                (
                    ["src/**".to_owned()].as_slice(),
                    ["api".to_owned()].as_slice()
                )
            );
            assert_eq!(task.acceptance_criteria, ["No `amount` is left."]);
            assert!(
                task.description.starts_with("Rename it everywhere."),
                "{}",
                task.description
            );
            assert!(
                task.description.ends_with("The field is `amountMinor`."),
                "{}",
                task.description
            );
            branches.push(store.branch_for_task(&task).await.unwrap());
        }
        assert!(
            branches[0].starts_with("refactor/rename-amount-amountminor-"),
            "{branches:?}"
        );
        assert!(branches.iter().all(|b| *b == branches[0]));
        assert_eq!(
            store.get_project(&t.lib).await.unwrap().status,
            ProjectStatus::Draft
        );
        let events = store.list_project_events(&t.lib, 20).await.unwrap();
        let approved = events.iter().find(|e| e.kind == "plan.approved").unwrap();
        assert_eq!(
            approved.payload["change_set"],
            "Rename amount to amountMinor"
        );

        // It is over: nothing can be changed, and not twice.
        assert!(
            refused(store.approve_change_set(&change.id, change.version).await)
                .contains("approved")
        );
        assert!(refused(store.delete_change_set(&change.id).await).contains("approved"));
        assert!(
            refused(store.describe_change_set(&change.id, "x", &t.all()).await)
                .contains("approved")
        );
        assert!(refused(store.save_change_plan(&change.id, &t.plan()).await).contains("approved"));
        assert!(refused(store.set_change_problem(&change.id, "x").await).contains("approved"));
    }

    #[tokio::test]
    async fn a_task_waits_for_the_one_in_the_other_project() {
        let t = Three::new().await;
        let store = &t.s.store;
        let planned = t.planned().await;
        let change = store
            .approve_change_set(&planned.id, planned.version)
            .await
            .unwrap();
        let lib = change.parts[0].task.clone().unwrap().id;
        let needs = || async {
            store.list_tasks_to_start(&t.s.web).await.unwrap()[0]
                .depends_on
                .clone()
        };
        assert_eq!(needs().await, std::slice::from_ref(&lib));
        // Both sides know each other, and only those of other projects.
        let keys = |tasks: &[lodestone_domain::LinkedTask]| {
            tasks.iter().map(|t| t.key.clone()).collect::<Vec<_>>()
        };
        let key = |n: usize| change.parts[n].task.clone().unwrap().key;
        let (needed, blocked) = store.tasks_elsewhere(&lib).await.unwrap();
        assert!(needed.is_empty());
        assert_eq!(keys(&blocked), [key(2), key(1)]);
        let web = change.parts.iter().find(|p| p.project_id == t.s.web);
        let web = web.unwrap().task.clone().unwrap().id;
        let (needed, blocked) = store.tasks_elsewhere(&web).await.unwrap();
        assert_eq!((keys(&needed), blocked.len()), (vec![key(0)], 0));
        store
            .set_task_status(&lib, TaskStatus::Ready, None)
            .await
            .unwrap();
        store
            .set_task_status(&lib, TaskStatus::InProgress, None)
            .await
            .unwrap();
        assert_eq!(needs().await, std::slice::from_ref(&lib));
        store
            .set_task_status(&lib, TaskStatus::Verifying, None)
            .await
            .unwrap();
        store
            .set_task_status(&lib, TaskStatus::Done, None)
            .await
            .unwrap();
        assert!(needs().await.is_empty());
        // What the task needs is still known.
        assert_eq!(
            store.list_tasks(&t.s.web).await.unwrap()[0].depends_on,
            [lib]
        );
    }

    #[tokio::test]
    async fn nobody_approves_what_they_have_not_seen() {
        let t = Three::new().await;
        let store = &t.s.store;
        let described = t.described().await;
        assert!(refused(
            store
                .approve_change_set(&described.id, described.version)
                .await
        )
        .contains("not planned"));
        let planned = t.planned().await;
        let again = store
            .save_change_plan(&planned.id, &t.plan())
            .await
            .unwrap();
        assert!(
            refused(store.approve_change_set(&planned.id, planned.version).await)
                .contains("another one")
        );

        // The links changed: the new order is there to be looked at.
        t.link(&t.s.billing, &t.s.web).await;
        assert!(
            refused(store.approve_change_set(&again.id, again.version).await).contains("links")
        );
        let now = store.get_change_set(&again.id).await.unwrap();
        let (web, billing, lib) = (t.s.web.as_str(), t.s.billing.as_str(), t.lib.as_str());
        assert_eq!(
            waits(&now),
            [
                (lib, vec![]),
                (billing, vec![lib]),
                (web, vec![lib, billing])
            ]
        );
        assert!(store.list_tasks(&t.lib).await.unwrap().is_empty());
        assert!(
            refused(store.approve_change_set(&now.id, again.version).await).contains("another one")
        );
        store
            .approve_change_set(&now.id, now.version)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_plan_that_changes_nothing_cannot_be_approved() {
        let t = Three::new().await;
        let mut plan = t.plan();
        plan.parts.iter_mut().for_each(|p| p.plan = None);
        let id = t.described().await.id;
        let planned = t.s.store.save_change_plan(&id, &plan).await.unwrap();
        assert_eq!(planned.state, ChangeSetState::Planned);
        assert!(
            refused(t.s.store.approve_change_set(&id, planned.version).await).contains("nothing")
        );
    }
}
