//! Change sets: one request for several projects, how it was planned, and in which order its parts run.

use std::collections::HashMap;

use lodestone_domain::changes::answer::check_part;
use lodestone_domain::changes::check_request;
use lodestone_domain::changes::order::{order, Place};
use lodestone_domain::{
    ChangePart, ChangePlan, ChangeSet, ChangeSetState, ChangeTalk, LinkedTask, PartPlan,
    WorkVerdict,
};
use sqlx::SqliteConnection;

use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

impl Store {
    /// Keeps a request for several projects of a workspace. Nothing is planned yet.
    pub async fn create_change_set(
        &self,
        workspace_id: &str,
        request: &str,
        project_ids: &[String],
    ) -> StoreResult<ChangeSet> {
        let request = check_request(request).map_err(StoreError::Invalid)?;
        let mut tx = self.begin_write().await?;
        let (id, now) = (new_id(), now_ms());
        sqlx::query!(
            "INSERT INTO change_sets (id, workspace_id, request, created_at, updated_at)
             SELECT ?, id, ?, ?, ? FROM workspaces WHERE id = ?",
            id,
            request,
            now,
            now,
            workspace_id
        )
        .execute(&mut *tx)
        .await?;
        choose_projects(&mut tx, &id, workspace_id, project_ids).await?;
        let change = read_change_set(&mut tx, &id).await?;
        tx.commit().await?;
        Ok(change)
    }

    /// Changes the request or the projects before it is approved. Its plan is for the old words, so it goes.
    /// Nothing happens when both are the same.
    pub async fn describe_change_set(
        &self,
        id: &str,
        request: &str,
        project_ids: &[String],
    ) -> StoreResult<ChangeSet> {
        let request = check_request(request).map_err(StoreError::Invalid)?;
        let mut tx = self.begin_write().await?;
        let change = require_open(&mut tx, id).await?;
        let is_chosen = |p: &ChangePart| project_ids.contains(&p.project_id);
        if change.request == request
            && change.parts.len() == project_ids.len()
            && change.parts.iter().all(is_chosen)
        {
            return Ok(change);
        }
        sqlx::query!(
            "UPDATE change_sets SET request = ?, title = '', contract = '', problem = NULL, planned_at = NULL WHERE id = ?",
            request,
            id
        )
        .execute(&mut *tx)
        .await?;
        choose_projects(&mut tx, id, &change.workspace_id, project_ids).await?;
        let change = touched(&mut tx, id).await?;
        tx.commit().await?;
        Ok(change)
    }

    /// Keeps how a change set was planned, in the order that the links between its projects ask for. What was said about
    /// an older plan goes.
    pub async fn save_change_plan(&self, id: &str, plan: &ChangePlan) -> StoreResult<ChangeSet> {
        self.save_plan(id, plan, None).await
    }

    /// The same for a plan that was changed because of what the user said, with the answer to that.
    pub async fn save_revised_plan(
        &self,
        id: &str,
        plan: &ChangePlan,
        [wish, answer]: [&str; 2],
    ) -> StoreResult<ChangeSet> {
        self.save_plan(id, plan, Some([wish, answer])).await
    }

    /// Changes the part of one project by hand. `seen` is the version that the user began with.
    pub async fn edit_change_part(
        &self,
        id: &str,
        seen: i64,
        project_id: &str,
        plan: &PartPlan,
    ) -> StoreResult<ChangeSet> {
        let problems = check_part(plan, "of this project");
        if !problems.is_empty() {
            let all: Vec<_> = problems.iter().map(ToString::to_string).collect();
            return Err(StoreError::Invalid(all.join("\n")));
        }
        let mut tx = self.begin_write().await?;
        let change = require_open(&mut tx, id).await?;
        if change.version != seen {
            let why = "This plan has changed since you read it. Look at it again, then change it.";
            return Err(StoreError::Invalid(why.into()));
        }
        let has = |p: &ChangePart| p.project_id == project_id && p.plan.is_some();
        if !change.parts.iter().any(has) {
            return Err(StoreError::not_found("part of the plan", project_id));
        }
        let task = to_json("change_set_parts.plan", plan)?;
        sqlx::query!(
            "UPDATE change_set_parts SET plan = ? WHERE change_set_id = ? AND project_id = ?",
            task,
            id,
            project_id
        )
        .execute(&mut *tx)
        .await?;
        let change = touched(&mut tx, id).await?;
        tx.commit().await?;
        Ok(change)
    }

    async fn save_plan(
        &self,
        id: &str,
        plan: &ChangePlan,
        said: Option<[&str; 2]>,
    ) -> StoreResult<ChangeSet> {
        let mut tx = self.begin_write().await?;
        let change = require_open(&mut tx, id).await?;
        let is_planned =
            |p: &ChangePart| plan.parts.iter().any(|new| new.project_id == p.project_id);
        if change.parts.len() != plan.parts.len() || !change.parts.iter().all(is_planned) {
            let why = "The projects of this change set are others than those it was planned for. Plan it again.";
            return Err(StoreError::Invalid(why.into()));
        }
        let now = now_ms();
        sqlx::query!(
            "UPDATE change_sets SET title = ?, contract = ?, problem = NULL, planned_at = ? WHERE id = ?",
            plan.title,
            plan.contract,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        for (position, part) in (0_i64..).zip(&plan.parts) {
            let task = part.plan.as_ref();
            let task = task
                .map(|t| to_json("change_set_parts.plan", t))
                .transpose()?;
            sqlx::query!(
                "UPDATE change_set_parts SET position = ?, why = ?, plan = ? WHERE change_set_id = ? AND project_id = ?",
                position,
                part.why,
                task,
                id,
                part.project_id
            )
            .execute(&mut *tx)
            .await?;
        }
        match said {
            Some([wish, answer]) => {
                sqlx::query!(
                    "INSERT INTO change_set_talk (change_set_id, wish, answer, created_at) VALUES (?, ?, ?, ?)",
                    id,
                    wish,
                    answer,
                    now
                )
                .execute(&mut *tx)
                .await?;
            }
            None => {
                sqlx::query!("DELETE FROM change_set_talk WHERE change_set_id = ?", id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        let planned = read_change_set(&mut tx, id).await?;
        let places = places_by_links(&mut tx, &planned).await?;
        set_places(&mut tx, &planned, &places).await?;
        let change = touched(&mut tx, id).await?;
        tx.commit().await?;
        Ok(change)
    }

    /// Notes why a change set could not be planned. A plan that it has already stays.
    pub async fn set_change_problem(&self, id: &str, problem: &str) -> StoreResult<ChangeSet> {
        let mut tx = self.begin_write().await?;
        require_open(&mut tx, id).await?;
        sqlx::query!(
            "UPDATE change_sets SET problem = ? WHERE id = ?",
            problem,
            id
        )
        .execute(&mut *tx)
        .await?;
        let change = touched(&mut tx, id).await?;
        tx.commit().await?;
        Ok(change)
    }

    /// One change set.
    pub async fn get_change_set(&self, id: &str) -> StoreResult<ChangeSet> {
        let mut tx = self.pool.begin().await?;
        read_change_set(&mut tx, id).await
    }

    /// The change sets of a workspace, newest first.
    pub async fn list_change_sets(&self, workspace_id: &str) -> StoreResult<Vec<ChangeSet>> {
        let mut tx = self.pool.begin().await?;
        let ids = sqlx::query_scalar!(
            "SELECT id FROM change_sets WHERE workspace_id = ? ORDER BY created_at DESC, rowid DESC",
            workspace_id
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut all = Vec::with_capacity(ids.len());
        for id in ids {
            all.push(read_change_set(&mut tx, &id).await?);
        }
        Ok(all)
    }

    /// Deletes a change set that is not approved. An approved one has tasks, and says which belong together.
    pub async fn delete_change_set(&self, id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        require_open(&mut tx, id).await?;
        sqlx::query!("DELETE FROM change_sets WHERE id = ?", id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Reads one change set as a whole.
pub(crate) async fn read_change_set(tx: &mut SqliteConnection, id: &str) -> StoreResult<ChangeSet> {
    let row = sqlx::query!(
        "SELECT workspace_id, request, title, contract, problem, version, planned_at, approved_at, started_at, created_at, updated_at
         FROM change_sets WHERE id = ?",
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| StoreError::not_found("change set", id))?;
    let state = match (row.approved_at, row.planned_at) {
        (Some(_), _) => ChangeSetState::Approved,
        (None, Some(_)) => ChangeSetState::Planned,
        (None, None) => ChangeSetState::Described,
    };
    let talk = sqlx::query_as!(
        ChangeTalk,
        "SELECT wish, answer, created_at FROM change_set_talk WHERE change_set_id = ? ORDER BY id",
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(ChangeSet {
        talk,
        id: id.to_owned(),
        workspace_id: row.workspace_id,
        request: row.request,
        title: row.title,
        contract: row.contract,
        state,
        problem: row.problem,
        parts: read_parts(tx, id).await?,
        version: row.version,
        started_at: row.started_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

async fn read_parts(tx: &mut SqliteConnection, id: &str) -> StoreResult<Vec<ChangePart>> {
    let mut waits: HashMap<String, Vec<String>> = HashMap::new();
    let rows = sqlx::query!(
        "SELECT w.project_id, w.waits_for_id FROM change_set_waits w
         JOIN change_set_parts p ON p.change_set_id = w.change_set_id AND p.project_id = w.waits_for_id
         WHERE w.change_set_id = ? ORDER BY p.position",
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    for row in rows {
        waits
            .entry(row.project_id)
            .or_default()
            .push(row.waits_for_id);
    }
    let rows = sqlx::query!(
        r#"SELECT c.project_id, c.why, c.plan, c.in_circle AS "in_circle: bool", t.id AS "task_id?: String",
            k.task_key AS "key?: String", t.title AS "title?: String", t.status AS "status?: String",
            t.commit_sha AS "commit_sha?: String", c.approved_commit, c.rolled_back_commit
         FROM change_set_parts c LEFT JOIN tasks t ON t.id = c.task_id LEFT JOIN task_keys k ON k.task_id = t.id
         WHERE c.change_set_id = ? ORDER BY c.position"#,
        id
    )
    .fetch_all(tx)
    .await?;
    let parts = rows.into_iter().map(|r| {
        let plan = r
            .plan
            .map(|json| from_json::<PartPlan>("change_set_parts.plan", &json));
        let task = match (r.task_id, r.key, r.title, r.status) {
            (Some(id), Some(key), Some(title), Some(status)) => Some(LinkedTask {
                id,
                project_id: r.project_id.clone(),
                key,
                title,
                status: parse(&status)?,
            }),
            _ => None,
        };
        let verdict = task.as_ref().and_then(|t| {
            let (approved, back) = (&r.approved_commit, &r.rolled_back_commit);
            let commit = r.commit_sha.as_deref();
            WorkVerdict::of(t.status, commit, approved.as_deref(), back.as_deref())
        });
        Ok(ChangePart {
            verdict,
            waits_for: waits.remove(&r.project_id).unwrap_or_default(),
            project_id: r.project_id,
            why: r.why,
            plan: plan.transpose()?,
            in_circle: r.in_circle,
            task,
        })
    });
    parts.collect()
}

/// Reads a change set that can still be changed.
pub(crate) async fn require_open(tx: &mut SqliteConnection, id: &str) -> StoreResult<ChangeSet> {
    let change = read_change_set(tx, id).await?;
    if change.state == ChangeSetState::Approved {
        let why = "This change set is approved and can no longer be changed.";
        return Err(StoreError::Invalid(why.into()));
    }
    Ok(change)
}

/// Notes that a change set is another one now, and reads it.
pub(crate) async fn touched(tx: &mut SqliteConnection, id: &str) -> StoreResult<ChangeSet> {
    let now = now_ms();
    sqlx::query!(
        "UPDATE change_sets SET version = version + 1, updated_at = ? WHERE id = ?",
        now,
        id
    )
    .execute(&mut *tx)
    .await?;
    read_change_set(tx, id).await
}

/// Gives a change set one empty part for each of these projects.
async fn choose_projects(
    tx: &mut SqliteConnection,
    id: &str,
    workspace_id: &str,
    project_ids: &[String],
) -> StoreResult<()> {
    if project_ids.is_empty() {
        return Err(StoreError::Invalid("Choose at least one project.".into()));
    }
    sqlx::query!("DELETE FROM change_set_parts WHERE change_set_id = ?", id)
        .execute(&mut *tx)
        .await?;
    for (position, project_id) in (0_i64..).zip(project_ids) {
        let added = sqlx::query!(
            "INSERT OR IGNORE INTO change_set_parts (change_set_id, project_id, position)
             SELECT ?, id, ? FROM projects WHERE id = ? AND workspace_id = ?",
            id,
            position,
            project_id,
            workspace_id
        )
        .execute(&mut *tx)
        .await?;
        if added.rows_affected() == 0 {
            let why = "A change set needs different projects of one workspace. Choose them again.";
            return Err(StoreError::Invalid(why.into()));
        }
    }
    Ok(())
}

/// Where the parts that change stand as the links are now. What the links leave open stays as it is.
pub(crate) async fn places_by_links(
    tx: &mut SqliteConnection,
    change: &ChangeSet,
) -> StoreResult<Vec<Place>> {
    let rows = sqlx::query!(
        "SELECT l.from_id, l.to_id FROM project_links l JOIN projects p ON p.id = l.from_id
         WHERE p.workspace_id = ? ORDER BY l.created_at, l.rowid",
        change.workspace_id
    )
    .fetch_all(tx)
    .await?;
    let links: Vec<_> = rows.into_iter().map(|r| (r.from_id, r.to_id)).collect();
    let changed = change.parts.iter().filter(|p| p.plan.is_some());
    let projects: Vec<_> = changed.map(|p| p.project_id.clone()).collect();
    Ok(order(&projects, &links))
}

/// The places that the parts of a change set have now.
pub(crate) fn places_of(change: &ChangeSet) -> Vec<Place> {
    let changed = change.parts.iter().filter(|p| p.plan.is_some());
    let place = |p: &ChangePart| Place {
        project_id: p.project_id.clone(),
        waits_for: p.waits_for.clone(),
        in_circle: p.in_circle,
    };
    changed.map(place).collect()
}

/// Writes the places. The projects that stay as they are come last.
pub(crate) async fn set_places(
    tx: &mut SqliteConnection,
    change: &ChangeSet,
    places: &[Place],
) -> StoreResult<()> {
    let id = &change.id;
    sqlx::query!("DELETE FROM change_set_waits WHERE change_set_id = ?", id)
        .execute(&mut *tx)
        .await?;
    for (position, place) in (0_i64..).zip(places) {
        sqlx::query!(
            "UPDATE change_set_parts SET position = ?, in_circle = ? WHERE change_set_id = ? AND project_id = ?",
            position,
            place.in_circle,
            id,
            place.project_id
        )
        .execute(&mut *tx)
        .await?;
        for other in &place.waits_for {
            sqlx::query!(
                "INSERT INTO change_set_waits (change_set_id, project_id, waits_for_id) VALUES (?, ?, ?)",
                id,
                place.project_id,
                other
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    let same = change.parts.iter().filter(|p| p.plan.is_none());
    for (position, part) in (places.len() as i64..).zip(same) {
        sqlx::query!(
            "UPDATE change_set_parts SET position = ?, in_circle = 0 WHERE change_set_id = ? AND project_id = ?",
            position,
            id,
            part.project_id
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Before a project is deleted: a plan that it is part of no longer fits together, so it has to be made again.
pub(crate) async fn forget_plans_with(
    tx: &mut SqliteConnection,
    project_id: &str,
) -> StoreResult<()> {
    sqlx::query!(
        "UPDATE change_sets SET title = '', contract = '', planned_at = NULL, version = version + 1,
            problem = 'A project that was part of the plan was deleted. Plan it again.'
         WHERE approved_at IS NULL AND planned_at IS NOT NULL
            AND id IN (SELECT change_set_id FROM change_set_parts WHERE project_id = ? AND plan IS NOT NULL)",
        project_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE change_set_parts SET why = '', plan = NULL, in_circle = 0 WHERE change_set_id IN
            (SELECT c.id FROM change_sets c JOIN change_set_parts p ON p.change_set_id = c.id
             WHERE p.project_id = ? AND c.planned_at IS NULL)",
        project_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM change_set_waits WHERE change_set_id IN
            (SELECT c.id FROM change_sets c JOIN change_set_parts p ON p.change_set_id = c.id
             WHERE p.project_id = ? AND c.planned_at IS NULL)",
        project_id
    )
    .execute(tx)
    .await?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use lodestone_domain::{
        ChangePlan, ChangeSet, LinkDraft, LinkKind, PartPlan, PlannedChange, TaskSize,
    };

    use crate::links::testing::{project, Setup};

    /// Three projects: `lib` gives code to `billing-api` and `web-app`.
    pub(crate) struct Three {
        pub(crate) s: Setup,
        pub(crate) lib: String,
    }

    impl Three {
        pub(crate) async fn new() -> Self {
            let s = Setup::new().await;
            let lib = project(&s.store, &s.workspace, "shared-lib").await;
            let three = Self { s, lib };
            three.link(&three.lib, &three.s.billing).await;
            three.link(&three.lib, &three.s.web).await;
            three
        }

        pub(crate) async fn link(&self, from: &str, to: &str) {
            let draft = LinkDraft {
                from_id: from.into(),
                to_id: to.into(),
                kind: LinkKind::Library,
                title: "@acme/invoices".into(),
                note: String::new(),
                task_ids: vec![],
            };
            self.s.store.create_link(draft).await.unwrap();
        }

        pub(crate) fn all(&self) -> Vec<String> {
            vec![self.s.web.clone(), self.s.billing.clone(), self.lib.clone()]
        }

        pub(crate) async fn described(&self) -> ChangeSet {
            let (store, workspace) = (&self.s.store, &self.s.workspace);
            store
                .create_change_set(workspace, " Rename amount ", &self.all())
                .await
                .unwrap()
        }

        /// Every project changes, in the order web, billing, lib.
        pub(crate) fn plan(&self) -> ChangePlan {
            let part = |project_id: String| PlannedChange {
                why: "It has the field.".into(),
                plan: Some(part("Rename the field")),
                project_id,
            };
            ChangePlan {
                title: "Rename amount to amountMinor".into(),
                contract: "The field is `amountMinor`.".into(),
                parts: self.all().into_iter().map(part).collect(),
            }
        }

        pub(crate) async fn planned(&self) -> ChangeSet {
            let id = self.described().await.id;
            self.s
                .store
                .save_change_plan(&id, &self.plan())
                .await
                .unwrap()
        }
    }

    pub(crate) fn part(title: &str) -> PartPlan {
        PartPlan {
            title: title.into(),
            description: "Rename it everywhere.".into(),
            tags: vec!["api".into()],
            size: TaskSize::M,
            scope_paths: vec!["src/**".into()],
            context_files: vec!["README.md".into()],
            acceptance_criteria: vec!["No `amount` is left.".into()],
            token_estimate: 60_000,
        }
    }

    /// Each part that changes: its project, and the projects it waits for.
    pub(crate) fn waits(change: &ChangeSet) -> Vec<(&str, Vec<&str>)> {
        let parts = change.parts.iter().filter(|p| p.plan.is_some());
        let waits = parts.map(|p| {
            let others = p.waits_for.iter().map(String::as_str);
            (p.project_id.as_str(), others.collect())
        });
        waits.collect()
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{ChangeSetState, PartPlan};

    use super::testing::{part, waits, Three};
    use crate::links::testing::project;
    use crate::{StoreError, StoreResult};

    fn refused<T: std::fmt::Debug>(result: StoreResult<T>) -> String {
        match result {
            Err(StoreError::Invalid(why)) => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_request_is_kept_with_its_projects() {
        let t = Three::new().await;
        let store = &t.s.store;
        let change = t.described().await;
        assert_eq!(
            (change.request.as_str(), change.state),
            ("Rename amount", ChangeSetState::Described)
        );
        let ids: Vec<_> = change.parts.iter().map(|p| p.project_id.clone()).collect();
        assert_eq!(ids, t.all());
        assert!(change
            .parts
            .iter()
            .all(|p| p.plan.is_none() && p.waits_for.is_empty() && p.why.is_empty()));
        assert_eq!(store.get_change_set(&change.id).await.unwrap(), change);

        let second = store
            .create_change_set(&t.s.workspace, "Another", &t.all()[..1])
            .await
            .unwrap();
        let all = store.list_change_sets(&t.s.workspace).await.unwrap();
        assert_eq!(all, [second, change.clone()]);
        store.delete_change_set(&change.id).await.unwrap();
        assert!(matches!(
            store.get_change_set(&change.id).await,
            Err(StoreError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn a_request_needs_words_and_projects_of_its_workspace() {
        let t = Three::new().await;
        let (store, ws) = (&t.s.store, &t.s.workspace);
        let other_ws = store.create_workspace("Other", "").await.unwrap().id;
        let stranger = project(store, &other_ws, "stranger").await;
        let new = |request: &'static str, ids: Vec<String>| async move {
            refused(store.create_change_set(ws, request, &ids).await)
        };
        assert!(new(" ", t.all()).await.contains("Write"));
        assert!(new("x", vec![]).await.contains("at least one"));
        assert!(new("x", vec![stranger]).await.contains("one workspace"));
        assert!(new("x", vec![t.lib.clone(), t.lib.clone()])
            .await
            .contains("different"));
        // Nothing is left of what was refused.
        assert_eq!(store.list_change_sets(ws).await.unwrap(), []);
        assert!(store
            .create_change_set("nobody", "x", &t.all())
            .await
            .is_err());
    }

    #[tokio::test]
    async fn a_plan_runs_in_the_order_of_the_links() {
        let t = Three::new().await;
        let change = t.planned().await;
        let (web, billing, lib) = (t.s.web.as_str(), t.s.billing.as_str(), t.lib.as_str());
        assert_eq!(change.state, ChangeSetState::Planned);
        assert_eq!(
            (change.title.as_str(), change.contract.as_str()),
            (
                "Rename amount to amountMinor",
                "The field is `amountMinor`."
            )
        );
        assert_eq!(
            waits(&change),
            [(lib, vec![]), (web, vec![lib]), (billing, vec![lib])]
        );
        assert!(change
            .parts
            .iter()
            .all(|p| !p.in_circle && p.task.is_none()));

        // A project that stays as it is comes last, whatever its place in the plan.
        let mut plan = t.plan();
        plan.parts[0].plan = None;
        let change = t.s.store.save_change_plan(&change.id, &plan).await.unwrap();
        assert_eq!(waits(&change), [(lib, vec![]), (billing, vec![lib])]);
        assert_eq!(change.parts[2].project_id, web);
    }

    #[tokio::test]
    async fn a_circle_of_links_runs_as_it_was_planned() {
        let t = Three::new().await;
        t.link(&t.s.billing, &t.s.web).await;
        t.link(&t.s.web, &t.s.billing).await;
        let change = t.planned().await;
        let (web, billing, lib) = (t.s.web.as_str(), t.s.billing.as_str(), t.lib.as_str());
        assert_eq!(
            waits(&change),
            [(lib, vec![]), (web, vec![lib]), (billing, vec![lib, web])]
        );
        let circle: Vec<_> = change.parts.iter().map(|p| p.in_circle).collect();
        assert_eq!(circle, [false, true, true]);
    }

    #[tokio::test]
    async fn other_words_or_projects_need_another_plan() {
        let t = Three::new().await;
        let store = &t.s.store;
        let change = t.planned().await;
        let mut same = t.all();
        same.reverse();
        let after = store
            .describe_change_set(&change.id, "Rename amount ", &same)
            .await
            .unwrap();
        assert_eq!(after, change);

        let after = store
            .describe_change_set(&change.id, "Rename it", &same)
            .await
            .unwrap();
        assert_eq!(
            (after.state, after.title.as_str(), after.contract.as_str()),
            (ChangeSetState::Described, "", "")
        );
        assert!(after.version > change.version);
        assert!(after
            .parts
            .iter()
            .all(|p| p.plan.is_none() && p.waits_for.is_empty()));

        // The projects changed while it was planned.
        let after = store
            .describe_change_set(&change.id, "Rename it", &same[..2])
            .await
            .unwrap();
        assert_eq!(after.parts.len(), 2);
        assert!(refused(store.save_change_plan(&change.id, &t.plan()).await).contains("others"));
        assert!(
            refused(store.describe_change_set(&change.id, "x", &[]).await).contains("at least one")
        );
        assert_eq!(store.get_change_set(&change.id).await.unwrap(), after);
    }

    #[tokio::test]
    async fn what_was_said_about_a_plan_stays_until_it_is_made_anew() {
        let t = Three::new().await;
        let store = &t.s.store;
        let change = t.planned().await;
        assert_eq!(change.talk, []);
        let mut plan = t.plan();
        plan.title = "Shorter".into();
        for said in [["Shorter, please", "It is shorter."], ["Why web?", ""]] {
            let saved = store.save_revised_plan(&change.id, &plan, said).await;
            assert_eq!(saved.unwrap().title, "Shorter");
        }
        let now = store.get_change_set(&change.id).await.unwrap();
        let said: Vec<_> = now.talk.iter().map(|t| [&t.wish, &t.answer]).collect();
        assert_eq!(
            said,
            [["Shorter, please", "It is shorter."], ["Why web?", ""]]
        );
        let anew = store.save_change_plan(&change.id, &plan).await.unwrap();
        assert_eq!(anew.talk, []);
    }

    #[tokio::test]
    async fn a_part_is_changed_by_hand_only_as_it_was_seen() {
        let t = Three::new().await;
        let (store, web) = (&t.s.store, &t.s.web);
        let change = t.planned().await;
        let edit = |seen: i64, project: String, plan: PartPlan| {
            let id = change.id.clone();
            async move { store.edit_change_part(&id, seen, &project, &plan).await }
        };
        let own = part("Only the table");
        let edited = edit(change.version, web.clone(), own.clone())
            .await
            .unwrap();
        let of = |id: &str| {
            let found = edited.parts.iter().find(|p| p.project_id == id);
            found.unwrap().plan.clone().unwrap()
        };
        assert_eq!(of(web), own);
        assert_eq!(of(&t.lib), part("Rename the field"));
        assert_eq!(waits(&edited), waits(&change));

        // Somebody else was faster, it cannot work, or there is nothing to change.
        assert!(refused(edit(change.version, web.clone(), own.clone()).await).contains("since"));
        let mut bad = own.clone();
        (bad.title, bad.scope_paths) = (String::new(), vec!["../other".into()]);
        let why = refused(edit(edited.version, web.clone(), bad).await);
        assert!(why.contains("title") && why.contains("../other"), "{why}");
        assert!(edit(edited.version, "nobody".into(), own.clone())
            .await
            .is_err());
        let done = store.approve_change_set(&change.id, edited.version).await;
        done.unwrap();
        assert!(refused(edit(edited.version + 1, web.clone(), own).await).contains("approved"));
    }

    #[tokio::test]
    async fn a_problem_is_kept_until_it_is_planned() {
        let t = Three::new().await;
        let store = &t.s.store;
        let change = t.planned().await;
        let failed = store
            .set_change_problem(&change.id, "No connection.")
            .await
            .unwrap();
        assert_eq!(
            (failed.problem.as_deref(), failed.state),
            (Some("No connection."), ChangeSetState::Planned)
        );
        let planned = store.save_change_plan(&change.id, &t.plan()).await.unwrap();
        assert_eq!(planned.problem, None);
    }

    #[tokio::test]
    async fn a_deleted_project_takes_the_plan_with_it() {
        let t = Three::new().await;
        let store = &t.s.store;
        let change = t.planned().await;
        // One that stays as it is takes nothing with it.
        let mut plan = t.plan();
        plan.parts[0].plan = None;
        let other = t.described().await.id;
        store.save_change_plan(&other, &plan).await.unwrap();
        store.delete_project(&t.s.web).await.unwrap();

        let after = store.get_change_set(&change.id).await.unwrap();
        assert_eq!(
            (after.state, after.parts.len()),
            (ChangeSetState::Described, 2)
        );
        assert!(after.problem.unwrap().contains("deleted"));
        assert!(after
            .parts
            .iter()
            .all(|p| p.plan.is_none() && p.waits_for.is_empty() && p.why.is_empty()));
        let other = store.get_change_set(&other).await.unwrap();
        assert_eq!(
            (other.state, other.parts.len()),
            (ChangeSetState::Planned, 2)
        );
    }
}
