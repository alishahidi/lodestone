//! Turns an approved plan into milestones and tasks.

use std::collections::HashMap;

use lodestone_domain::plan::{PlannedTask, Roadmap};
use lodestone_domain::{keys, AttachedTo, BranchChoice, Milestone, PlanDraft};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::attached::give_files;
use crate::branches::note_branch;
use crate::events::{event_kinds, insert_event, NewEvent};
use crate::inbox_apply::forget_planned_drafts;
use crate::milestones::{insert_milestone, next_order, MilestoneRow};
use crate::tasks::{insert_task, replace_dependencies};
use crate::{new_id, now_ms, NewMilestone, NewTask, Store, StoreError, StoreResult};

impl Store {
    /// Creates the milestones and tasks of the plan the project has written, behind those it has
    /// already. All of them or none. `roadmap_version` is the version of `roadmap.json` that
    /// `roadmap` was read from: a plan that changed since then is refused.
    pub async fn approve_plan(
        &self,
        project_id: &str,
        roadmap: &Roadmap,
        roadmap_version: i64,
    ) -> StoreResult<PlanDraft> {
        self.approve_plan_on(project_id, roadmap, roadmap_version, None)
            .await
    }

    /// The same, for the branch that was chosen: finished work comes into the user's folder there.
    pub async fn approve_plan_on(
        &self,
        project_id: &str,
        roadmap: &Roadmap,
        roadmap_version: i64,
        chosen: Option<&BranchChoice>,
    ) -> StoreResult<PlanDraft> {
        let mut tx = self.begin_write().await?;
        if let Some(chosen) = chosen {
            note_branch(&mut tx, project_id, chosen).await?;
        }
        require_current(&mut tx, project_id, roadmap_version).await?;
        let now = now_ms();
        let request = sqlx::query_scalar!(
            "SELECT request FROM plan_drafts WHERE project_id = ?",
            project_id
        )
        .fetch_one(&mut *tx)
        .await?;
        let branch =
            chosen.map_or_else(|| keys::branch_for(&request, &new_id()), |b| b.name.clone());
        let milestones = insert_plan(
            &mut tx,
            project_id,
            roadmap,
            (&branch, chosen.is_some()),
            now,
        )
        .await?;
        sqlx::query!(
            "UPDATE documents SET approved = 1
             WHERE project_id = ? AND kind IN ('rules', 'prd', 'architecture', 'roadmap')",
            project_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE plan_drafts SET approved_at = ?, updated_at = ? WHERE project_id = ?",
            now,
            now,
            project_id
        )
        .execute(&mut *tx)
        .await?;
        forget_planned_drafts(&mut tx, project_id, &request).await?;
        let payload = json!({ "milestones": milestones, "tasks": roadmap.tasks().count() });
        insert_event(
            &mut tx,
            &NewEvent::new(event_kinds::PLAN_APPROVED, Some(project_id), None, payload),
        )
        .await?;
        tx.commit().await?;
        self.has_work_again(project_id).await?;
        self.require_plan_draft(project_id).await
    }

    /// The ids of the projects whose plan is written and waits for approval, each with the moment when it was written.
    pub async fn projects_to_approve(&self) -> StoreResult<HashMap<String, i64>> {
        let rows = sqlx::query!(
            r#"SELECT project_id, roadmap_at AS "roadmap_at!" FROM plan_drafts
               WHERE approved_at IS NULL AND roadmap_at IS NOT NULL AND roadmap_size = size"#
        );
        let rows = rows.fetch_all(&self.pool).await?.into_iter();
        Ok(rows.map(|r| (r.project_id, r.roadmap_at)).collect())
    }

    /// The milestones of the project's approved plan, in order. Empty when it is not approved.
    pub async fn approved_milestones(&self, project_id: &str) -> StoreResult<Vec<Milestone>> {
        let rows = sqlx::query_as!(
            MilestoneRow,
            r#"SELECT m.id, m.project_id, m.title, m.goal, m."order", m.branch, m.in_folder AS "in_folder: bool", m.plan, m.status, m.created_at, m.updated_at
               FROM milestones m
               JOIN plan_drafts d ON d.project_id = m.project_id AND d.approved_at = m.created_at
               WHERE m.project_id = ? ORDER BY m."order", m.id"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Milestone::try_from).collect()
    }
}

/// Checks that the plan is written, not approved yet, and still the one the caller read.
async fn require_current(
    conn: &mut SqliteConnection,
    project_id: &str,
    roadmap_version: i64,
) -> StoreResult<()> {
    let invalid = |why: &str| Err(StoreError::Invalid(why.into()));
    let draft = sqlx::query!(
        "SELECT size, roadmap_at, roadmap_size, approved_at FROM plan_drafts WHERE project_id = ?",
        project_id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| StoreError::not_found("plan", project_id))?;
    if draft.approved_at.is_some() {
        return invalid("This plan is approved already.");
    }
    let Some(roadmap_at) = draft
        .roadmap_at
        .filter(|_| draft.roadmap_size.as_ref() == Some(&draft.size))
    else {
        return invalid("This plan has no roadmap yet.");
    };
    let version = sqlx::query_scalar!(
        "SELECT version FROM documents WHERE project_id = ? AND kind = 'roadmap'",
        project_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if version != Some(roadmap_version) {
        return invalid("The roadmap has changed. Read it again before you approve it.");
    }
    let newer = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM documents
         WHERE project_id = ? AND kind IN ('rules', 'prd', 'architecture') AND updated_at > ?",
        project_id,
        roadmap_at
    )
    .fetch_one(&mut *conn)
    .await?;
    if newer > 0 {
        return invalid(
            "The documents changed after the roadmap was written. Write the roadmap again.",
        );
    }
    Ok(())
}

/// Adds the milestones, then the tasks, then what they wait for: a task may need a later one.
/// Every milestone gets `now` as its time, which ties it to the approved plan.
async fn insert_plan(
    conn: &mut SqliteConnection,
    project_id: &str,
    roadmap: &Roadmap,
    (branch, in_folder): (&str, bool),
    now: i64,
) -> StoreResult<usize> {
    let first = next_order(conn, project_id).await?;
    let plan = in_folder.then(new_id);
    let ids: HashMap<&str, String> = roadmap.tasks().map(|t| (t.id.as_str(), new_id())).collect();
    for (order, planned) in (first..).zip(&roadmap.milestones) {
        let milestone = NewMilestone {
            project_id: project_id.into(),
            title: planned.title.clone(),
            goal: planned.goal.clone(),
            order,
            branch: Some(branch.into()),
            in_folder,
            plan: plan.clone(),
            ..Default::default()
        };
        let milestone_id = insert_milestone(conn, &milestone, now).await?;
        for (order, task) in (0..).zip(&planned.tasks) {
            let task = NewTask {
                id: ids.get(task.id.as_str()).cloned(),
                project_id: project_id.into(),
                milestone_id: Some(milestone_id.clone()),
                order,
                ..new_task(task)
            };
            insert_task(conn, &task).await?;
        }
    }
    for task in roadmap.tasks() {
        let id = task_id(&ids, &task.id)?;
        let needs: StoreResult<Vec<_>> = task.depends_on.iter().map(|n| task_id(&ids, n)).collect();
        replace_dependencies(conn, &id, &needs?).await?;
    }
    let words = |t: &PlannedTask| {
        let task = [&t.title, &t.description].into_iter();
        let all = task.chain(&t.acceptance_criteria).chain(&t.context_files);
        all.cloned().collect::<Vec<_>>().join("\n")
    };
    let tasks: StoreResult<Vec<_>> = roadmap
        .tasks()
        .map(|t| Ok((task_id(&ids, &t.id)?, words(t))))
        .collect();
    give_files(conn, &AttachedTo::Project(project_id.into()), &tasks?).await?;
    Ok(roadmap.milestones.len())
}

/// What the plan says about a task. Its place and its dependencies are added by the caller.
fn new_task(planned: &PlannedTask) -> NewTask {
    NewTask {
        title: planned.title.clone(),
        description: planned.description.clone(),
        tags: planned.tags.clone(),
        size: Some(planned.size),
        scope_paths: planned.scope_paths.clone(),
        context_files: planned.context_files.clone(),
        acceptance_criteria: planned.acceptance_criteria.clone(),
        token_estimate: planned.token_estimate,
        ..Default::default()
    }
}

/// The new id of a task, by its id in the plan.
fn task_id(ids: &HashMap<&str, String>, planned: &str) -> StoreResult<String> {
    ids.get(planned)
        .cloned()
        .ok_or_else(|| StoreError::Invalid(format!("The plan has no task {planned}.")))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use lodestone_domain::plan::{
        PlannedMilestone, PlannedTask, Roadmap, SizeAnswer, SizeEstimates,
    };
    use lodestone_domain::{DocumentKind, JobSize, Project, ProjectStatus, TaskSize, TaskStatus};

    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::{now_ms, NewDocument, Store, StoreError};

    fn planned(id: &str, needs: &[&str]) -> PlannedTask {
        PlannedTask {
            id: id.into(),
            title: format!("Task {id}"),
            description: "What to build.".into(),
            tags: vec!["db".into()],
            size: TaskSize::M,
            scope_paths: vec!["src/**".into()],
            context_files: vec!["README.md".into()],
            acceptance_criteria: vec!["It works.".into()],
            depends_on: needs.iter().map(|n| (*n).into()).collect(),
            token_estimate: 50_000,
        }
    }

    /// Two milestones. The first task waits for one of the second milestone.
    fn roadmap() -> Roadmap {
        let milestone = |title: &str, tasks| PlannedMilestone {
            title: title.into(),
            goal: format!("{title} is there."),
            token_estimate: 0,
            tasks,
        };
        Roadmap {
            token_estimate: 0,
            milestones: vec![
                milestone(
                    "Rates",
                    vec![planned("T1", &["T3"]), planned("T2", &["T1"])],
                ),
                milestone("Reports", vec![planned("T3", &[])]),
            ],
        }
    }

    async fn save(store: &Store, p: &Project, kind: DocumentKind, text: &str) -> i64 {
        let input = NewDocument {
            project_id: p.id.clone(),
            kind,
            path: format!("{kind}"),
        };
        let saved = store.save_document_version(&input, text).await.unwrap();
        saved.version
    }

    /// A project whose large plan is written. Gives the version of its roadmap.
    async fn written(store: &Store, p: &Project, request: &str) -> i64 {
        let answer = SizeAnswer {
            size: JobSize::Large,
            reasons: vec!["A new module.".into()],
            tags: vec![],
            token_estimates: SizeEstimates {
                small: 1,
                medium: 2,
                large: 3,
            },
        };
        let draft = store.save_plan_draft(&p.id, request, &answer).await;
        let draft = draft.unwrap();
        save(store, p, DocumentKind::Prd, request).await;
        store.set_plan_documents_at(&draft, now_ms()).await.unwrap();
        store.set_plan_roadmap_at(&draft, now_ms()).await.unwrap();
        save(store, p, DocumentKind::Roadmap, request).await
    }

    fn refused<T: std::fmt::Debug>(result: Result<T, StoreError>) -> String {
        match result {
            Err(StoreError::Invalid(why)) => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[tokio::test]
    async fn an_approved_plan_becomes_milestones_and_tasks() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let version = written(&store, &p, "Many currencies").await;
        let draft = store
            .approve_plan(&p.id, &roadmap(), version)
            .await
            .unwrap();
        assert!(draft.approved_at.is_some());

        let milestones = store.approved_milestones(&p.id).await.unwrap();
        let titles: Vec<_> = milestones.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(titles, ["Rates", "Reports"]);
        assert_eq!(milestones[0].goal, "Rates is there.");
        let tasks = store.list_tasks(&p.id).await.unwrap();
        // One branch for the whole plan.
        let branch = store.branch_for_task(&tasks[0]).await.unwrap();
        assert!(branch.starts_with("lodestone/many-currencies-"), "{branch}");
        assert!(milestones.iter().all(|m| m.branch == branch));
        let keys: Vec<_> = tasks.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["GYM-1", "GYM-2", "GYM-3"]);
        assert_eq!(tasks[0].milestone_id.as_ref(), Some(&milestones[0].id));
        assert_eq!(tasks[2].milestone_id.as_ref(), Some(&milestones[1].id));
        // The ids of the plan became the ids of the tasks.
        assert_eq!(tasks[0].depends_on, [tasks[2].id.clone()]);
        assert_eq!(tasks[1].depends_on, [tasks[0].id.clone()]);
        let first = &tasks[0];
        assert_eq!((first.size, first.status), (TaskSize::M, TaskStatus::Todo));
        assert_eq!(
            (first.token_estimate, first.title.as_str()),
            (50_000, "Task T1")
        );
        assert_eq!(first.scope_paths, ["src/**"]);
        assert_eq!(first.context_files, ["README.md"]);
        assert_eq!(first.acceptance_criteria, ["It works."]);
        assert_eq!(
            (first.tags.len(), first.description.as_str()),
            (1, "What to build.")
        );

        let documents = store.list_documents(&p.id).await.unwrap();
        assert!(documents.iter().all(|d| d.approved));
        let events = store.list_project_events(&p.id, 1).await.unwrap();
        assert_eq!(events[0].kind, "plan.approved");
        assert_eq!(events[0].payload["tasks"], 3);
    }

    #[tokio::test]
    async fn a_plan_is_approved_once_and_the_next_one_goes_behind_it() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let version = written(&store, &p, "Many currencies").await;
        let plan = roadmap();
        // Two clicks at the same time.
        let (a, b) = tokio::join!(
            store.approve_plan(&p.id, &plan, version),
            store.approve_plan(&p.id, &plan, version)
        );
        assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
        assert_eq!(store.list_tasks(&p.id).await.unwrap().len(), 3);

        // The first plan is over. The next one waits for approval, and then there is work again.
        for to in [ProjectStatus::Running, ProjectStatus::Completed] {
            store.set_project_status(&p.id, to, None).await.unwrap();
        }
        assert!(store.projects_to_approve().await.unwrap().is_empty());
        let version = written(&store, &p, "Invoices as PDF").await;
        let waiting = store.projects_to_approve().await.unwrap();
        let since = store.require_plan_draft(&p.id).await.unwrap().roadmap_at;
        assert_eq!(waiting, HashMap::from([(p.id.clone(), since.unwrap())]));
        assert!(store.approved_milestones(&p.id).await.unwrap().is_empty());
        store.approve_plan(&p.id, &plan, version).await.unwrap();
        assert!(store.projects_to_approve().await.unwrap().is_empty());
        let project = store.get_project(&p.id).await.unwrap();
        assert_eq!(project.status, ProjectStatus::Draft);
        let all = store.list_milestones(&p.id).await.unwrap();
        let orders: Vec<_> = all.iter().map(|m| m.order).collect();
        assert_eq!(orders, [0, 1, 2, 3]);
        assert_eq!(store.approved_milestones(&p.id).await.unwrap(), all[2..]);
        let tasks = store.list_tasks(&p.id).await.unwrap();
        assert_eq!(tasks[5].key, "GYM-6");
    }

    #[tokio::test]
    async fn only_the_plan_the_user_saw_is_approved() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let missing = store.approve_plan(&p.id, &roadmap(), 1).await;
        assert!(matches!(missing, Err(StoreError::NotFound { .. })));

        let version = written(&store, &p, "Many currencies").await;
        let approve = |version| {
            let store = store.clone();
            let id = p.id.clone();
            async move { store.approve_plan(&id, &roadmap(), version).await }
        };
        assert!(refused(approve(version + 1).await).contains("changed"));
        // The roadmap of a large plan is none for a medium one, until the size is large again.
        store.set_plan_size(&p.id, JobSize::Medium).await.unwrap();
        assert!(refused(approve(version).await).contains("no roadmap"));
        store.set_plan_size(&p.id, JobSize::Large).await.unwrap();

        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        save(&store, &p, DocumentKind::Prd, "Edited").await;
        assert!(refused(approve(version).await).contains("documents changed"));
        assert!(store.list_milestones(&p.id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_plan_that_cannot_be_kept_whole_leaves_nothing() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let version = written(&store, &p, "Many currencies").await;
        let mut plan = roadmap();
        plan.milestones[1].tasks[0].depends_on = vec!["T9".into()];
        let why = refused(store.approve_plan(&p.id, &plan, version).await);
        assert!(why.contains("T9"), "{why}");
        assert!(store.list_milestones(&p.id).await.unwrap().is_empty());
        assert!(store.list_tasks(&p.id).await.unwrap().is_empty());
        let draft = store.get_plan_draft(&p.id).await.unwrap().unwrap();
        assert_eq!(draft.approved_at, None);
        store
            .approve_plan(&p.id, &roadmap(), version)
            .await
            .unwrap();
        assert_eq!(store.list_tasks(&p.id).await.unwrap()[0].key, "GYM-1");
    }

    #[tokio::test]
    async fn an_approved_plan_stays_as_it_is() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let version = written(&store, &p, "Many currencies").await;
        let approved = store
            .approve_plan(&p.id, &roadmap(), version)
            .await
            .unwrap();
        let id = p.id.as_str();
        for change in [
            store.set_plan_size(id, JobSize::Small).await,
            store.save_plan_questions(id, &[]).await,
            store.set_plan_documents_at(&approved, 1).await,
            store.set_plan_roadmap_at(&approved, 1).await,
        ] {
            assert!(refused(change).contains("approved"));
        }
        assert_eq!(store.get_plan_draft(id).await.unwrap(), Some(approved));
        written(&store, &p, "Invoices as PDF").await;
        let next = store.get_plan_draft(id).await.unwrap().unwrap();
        assert_eq!(next.approved_at, None);
    }
}
