//! Takes over what the user accepted of a drop: all of it, or nothing.

use std::collections::BTreeSet;

use lodestone_domain::inbox::{
    acceptable, library_after, review, DropReview, Placed, Proposal, ProposalLook,
};
use lodestone_domain::{
    Addition, DecisionAuthor, InboxDrop, LibraryItem, LinkKind, ProjectLink, ProposalState,
    TaskDraft,
};
use sqlx::SqliteConnection;

use crate::decisions::insert_decision;
use crate::inbox::{read_proposals, settle};
use crate::library::{delete, insert, read_item, read_library, update, Place};
use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, ItemDraft, Store, StoreError, StoreResult};

impl Store {
    /// The proposals of a drop beside the library as it is now.
    pub async fn review_drop(&self, drop_id: &str) -> StoreResult<DropReview> {
        let mut tx = self.pool.begin().await?;
        let workspace_id = workspace_of(&mut tx, drop_id).await?;
        review_in(&mut tx, drop_id, &workspace_id).await
    }

    /// The items of the library as they would be when the accepted proposals of a drop are in it.
    pub async fn library_after_drop(&self, drop_id: &str) -> StoreResult<Vec<LibraryItem>> {
        let mut tx = self.pool.begin().await?;
        let workspace_id = workspace_of(&mut tx, drop_id).await?;
        let (proposals, items, projects) = beside(&mut tx, drop_id, &workspace_id).await?;
        Ok(library_after(proposals, items, &projects))
    }

    /// Accepts the proposals of a drop that the user has not decided about. Those that do not fit the library
    /// stay open, and those that start a program: they need a look of their own.
    pub async fn accept_open_proposals(&self, drop_id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        let workspace_id = workspace_of(&mut tx, drop_id).await?;
        let (proposals, items, projects) = beside(&mut tx, drop_id, &workspace_id).await?;
        let now = now_ms();
        for id in acceptable(proposals, items, &projects) {
            sqlx::query!(
                "UPDATE inbox_proposals SET state = 'accepted', updated_at = ? WHERE id = ?",
                now,
                id
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Takes over every accepted proposal of a drop as one change. `stamp` is that of the review the user saw:
    /// when something else would come out now, nothing is changed.
    pub async fn apply_drop(&self, drop_id: &str, stamp: &str) -> StoreResult<InboxDrop> {
        let mut tx = self.begin_write().await?;
        let workspace_id = workspace_of(&mut tx, drop_id).await?;
        let now = review_in(&mut tx, drop_id, &workspace_id).await?;
        if now.stamp != stamp {
            let why = "Something changed since you looked at this. Look at it again first.";
            return Err(StoreError::Invalid(why.into()));
        }
        let is_accepted = |l: &&ProposalLook| l.proposal.state == ProposalState::Accepted;
        let accepted: Vec<_> = now.proposals.iter().filter(is_accepted).collect();
        if accepted.is_empty() {
            return Err(StoreError::Invalid("Accept a proposal first.".into()));
        }
        for look in accepted {
            apply_one(&mut tx, &workspace_id, look).await?;
        }
        settle(&mut tx, drop_id).await?;
        tx.commit().await?;
        self.get_drop(drop_id).await
    }

    /// How the projects of a workspace depend on each other, oldest first.
    pub async fn list_project_links(&self, workspace_id: &str) -> StoreResult<Vec<ProjectLink>> {
        let rows = sqlx::query!(
            "SELECT l.id, l.from_id, l.to_id, l.kind, l.note, l.created_at FROM project_links l
             JOIN projects p ON p.id = l.from_id WHERE p.workspace_id = ? ORDER BY l.created_at, l.rowid",
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        let links = rows.into_iter().map(|r| {
            Ok(ProjectLink {
                kind: parse::<LinkKind>(&r.kind)?,
                id: r.id,
                from_id: r.from_id,
                to_id: r.to_id,
                note: r.note,
                created_at: r.created_at,
            })
        });
        links.collect()
    }

    /// The work that a project was asked for and that is not planned yet, oldest first.
    pub async fn list_task_drafts(&self, project_id: &str) -> StoreResult<Vec<TaskDraft>> {
        let mut connection = self.pool.acquire().await?;
        read_task_drafts(&mut connection, project_id).await
    }

    /// Deletes the draft of a task.
    pub async fn delete_task_draft(&self, id: &str) -> StoreResult<()> {
        let done = sqlx::query!("DELETE FROM task_drafts WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("task", id));
        }
        Ok(())
    }
}

/// See [`Store::list_task_drafts`]. Several are made in one moment, and their ids do not say which one was first.
async fn read_task_drafts(
    connection: &mut SqliteConnection,
    project_id: &str,
) -> StoreResult<Vec<TaskDraft>> {
    let rows = sqlx::query!(
        "SELECT id, project_id, title, description, done_when, created_at FROM task_drafts
             WHERE project_id = ? ORDER BY created_at, rowid",
        project_id
    )
    .fetch_all(connection)
    .await?;
    let drafts = rows.into_iter().map(|r| {
        Ok(TaskDraft {
            done_when: from_json("task_drafts.done_when", &r.done_when)?,
            id: r.id,
            project_id: r.project_id,
            title: r.title,
            description: r.description,
            created_at: r.created_at,
        })
    });
    drafts.collect()
}

/// Deletes the drafts of a project that `request` asked for: its plan is approved, so they are tasks now.
pub(crate) async fn forget_planned_drafts(
    tx: &mut SqliteConnection,
    project_id: &str,
    request: &str,
) -> StoreResult<()> {
    let drafts = read_task_drafts(&mut *tx, project_id).await?;
    // Of two with one title only the one whose words are there too: the other one may never have been asked for.
    let has_twin = |d: &TaskDraft| drafts.iter().any(|o| o.id != d.id && o.title == d.title);
    let is_planned = |d: &TaskDraft| {
        d.is_in(request) && (!has_twin(d) || request.contains(d.description.trim()))
    };
    for draft in drafts.iter().filter(|d| is_planned(d)) {
        sqlx::query!("DELETE FROM task_drafts WHERE id = ?", draft.id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

async fn workspace_of(connection: &mut SqliteConnection, drop_id: &str) -> StoreResult<String> {
    sqlx::query_scalar!("SELECT workspace_id FROM inbox_drops WHERE id = ?", drop_id)
        .fetch_optional(connection)
        .await?
        .ok_or_else(|| StoreError::not_found("drop", drop_id))
}

async fn review_in(
    connection: &mut SqliteConnection,
    drop_id: &str,
    workspace_id: &str,
) -> StoreResult<DropReview> {
    let (proposals, items, projects) = beside(connection, drop_id, workspace_id).await?;
    Ok(review(proposals, items, &projects))
}

/// The proposals of a drop, the items of its library, and the projects of its workspace.
async fn beside(
    connection: &mut SqliteConnection,
    drop_id: &str,
    workspace_id: &str,
) -> StoreResult<(Vec<Proposal>, Vec<LibraryItem>, BTreeSet<String>)> {
    let proposals = read_proposals(connection, drop_id).await?;
    let items = read_library(connection, workspace_id).await?;
    let projects = sqlx::query_scalar!(
        "SELECT id FROM projects WHERE workspace_id = ?",
        workspace_id
    )
    .fetch_all(connection)
    .await?;
    Ok((proposals, items, projects.into_iter().collect()))
}

async fn apply_one(
    tx: &mut SqliteConnection,
    workspace_id: &str,
    look: &ProposalLook,
) -> StoreResult<()> {
    let (id, title) = (&look.proposal.id, &look.proposal.draft.title);
    if let Some(why) = &look.problem {
        let why = format!("\"{title}\" cannot be applied: {why} Nothing was changed.");
        return Err(StoreError::Invalid(why));
    }
    for change in &look.changes {
        apply_change(tx, workspace_id, change).await?;
    }
    add(tx, title, &look.proposal.draft.adds).await?;
    let (state, now) = (ProposalState::Applied.as_str(), now_ms());
    sqlx::query!(
        "UPDATE inbox_proposals SET state = ?, updated_at = ? WHERE id = ?",
        state,
        now,
        id
    )
    .execute(tx)
    .await?;
    Ok(())
}

async fn apply_change(
    tx: &mut SqliteConnection,
    workspace_id: &str,
    change: &Placed,
) -> StoreResult<()> {
    let Some(body) = change.after.clone() else {
        let id = change.item_id.as_deref().unwrap_or_default();
        return delete(tx, id).await;
    };
    let mut draft = ItemDraft {
        name: change.name.clone(),
        used_by: change.used_by.clone(),
        body,
    };
    let Some(id) = &change.item_id else {
        let place = Place {
            workspace_id,
            project_id: None,
            overrides_id: None,
        };
        return insert(tx, &place, draft).await.map(drop);
    };
    // An earlier proposal may have changed it just now. This one was looked at with that change in it.
    let now = read_item(tx, id).await?;
    draft.used_by = now.used_by;
    update(tx, id, now.version, draft).await
}

/// Adds what is no item of the library.
async fn add(tx: &mut SqliteConnection, title: &str, adds: &Addition) -> StoreResult<()> {
    let (id, now) = (new_id(), now_ms());
    match adds {
        Addition::Nothing | Addition::Item { .. } => {}
        Addition::Decision { projects, why } => {
            for project_id in projects {
                insert_decision(tx, project_id, None, title, why, DecisionAuthor::User).await?;
            }
        }
        Addition::Task {
            project_id,
            description,
            done_when,
        } => {
            let done_when = to_json("task_drafts.done_when", done_when)?;
            sqlx::query!(
                "INSERT INTO task_drafts (id, project_id, title, description, done_when, created_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
                id,
                project_id,
                title,
                description,
                done_when,
                now
            )
            .execute(tx)
            .await?;
        }
        Addition::Link {
            from_id,
            to_id,
            link,
            note,
        } => {
            let (kind, note) = (link.as_str(), if note.is_empty() { title } else { note });
            sqlx::query!(
                "INSERT INTO project_links (id, from_id, to_id, kind, note, created_at)
                 VALUES (?, ?, ?, ?, ?, ?)",
                id,
                from_id,
                to_id,
                kind,
                note,
                now
            )
            .execute(tx)
            .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{
        Confidence, InboxState, ItemBody, ItemEdit, Material, MaterialContent, ProjectSettings,
        ProposalDraft, Removal,
    };

    use super::*;
    use crate::test_util::temp_store;
    use crate::{NewDrop, NewProject};

    fn body(text: &str) -> ItemBody {
        ItemBody::Rule {
            paths: vec![],
            priority: 50,
            text: text.into(),
        }
    }

    fn rule(text: &str, project: &str) -> Addition {
        Addition::Item {
            body: body(text),
            projects: Some(vec![project.into()]),
        }
    }

    fn draft(title: &str, adds: Addition, edits: Vec<ItemEdit>) -> ProposalDraft {
        ProposalDraft {
            title: title.into(),
            adds,
            edits,
            removes: vec![],
            excerpt: "x".into(),
            place: "notes.md".into(),
            is_quoted: true,
            confidence: Confidence::High,
            question: String::new(),
            overlap: None,
        }
    }

    struct Setup {
        store: Store,
        _dir: tempfile::TempDir,
        workspace: String,
        billing: String,
        mobile: String,
        java: String,
    }

    impl Setup {
        async fn new() -> Self {
            let (store, dir) = temp_store().await;
            let workspace = store.create_workspace("Acme", "").await.unwrap().id;
            let mut ids = vec![];
            for name in ["billing", "mobile"] {
                let new = NewProject {
                    workspace_id: workspace.clone(),
                    name: name.into(),
                    root_path: format!("/tmp/acme/{name}"),
                    stack_hint: String::new(),
                    settings: ProjectSettings::default(),
                };
                ids.push(store.create_project(&new).await.unwrap().id);
            }
            let java = ItemDraft {
                name: "Java style".into(),
                used_by: Some(vec![ids[0].clone()]),
                body: body("Use records.\nUse BigDecimal."),
            };
            let java = store
                .create_library_item(&workspace, java)
                .await
                .unwrap()
                .id;
            let [billing, mobile] = [ids.remove(0), ids.remove(0)];
            Self {
                store,
                _dir: dir,
                workspace,
                billing,
                mobile,
                java,
            }
        }

        fn edit(&self, old: &str, new: &str) -> Vec<ItemEdit> {
            vec![ItemEdit {
                item_id: self.java.clone(),
                old: old.into(),
                new: new.into(),
            }]
        }

        /// A drop with these proposals. Nobody has decided yet.
        async fn dropped(&self, drafts: &[ProposalDraft]) -> String {
            let new = NewDrop {
                name: "Notes".into(),
                material: vec![Material {
                    name: "notes.md".into(),
                    content: MaterialContent::Text("x".into()),
                }],
                notes: vec![],
            };
            let id = self.store.add_drop(&self.workspace, &new).await.unwrap().id;
            self.store.save_proposals(&id, drafts, &[]).await.unwrap();
            id
        }

        async fn stamp(&self, drop_id: &str) -> String {
            self.store.review_drop(drop_id).await.unwrap().stamp
        }

        async fn names(&self) -> Vec<(String, i64)> {
            let items = self.store.list_library(&self.workspace).await.unwrap();
            items.into_iter().map(|i| (i.name, i.version)).collect()
        }
    }

    #[tokio::test]
    async fn everything_accepted_goes_in_as_one_change() {
        let s = Setup::new().await;
        let (billing, mobile) = (s.billing.clone(), s.mobile.clone());
        let decision = Addition::Decision {
            projects: vec![billing.clone(), mobile.clone()],
            why: "Joins.".into(),
        };
        let task = Addition::Task {
            project_id: billing.clone(),
            description: "Before February.".into(),
            done_when: vec!["It answers 404.".into()],
        };
        let link = Addition::Link {
            from_id: billing.clone(),
            to_id: mobile.clone(),
            link: LinkKind::Events,
            note: String::new(),
        };
        let id = s
            .dropped(&[
                draft(
                    "Money",
                    rule("Minor units.", &billing),
                    s.edit("Use BigDecimal.", ""),
                ),
                draft(
                    "Records",
                    Addition::Nothing,
                    s.edit("records", "records for DTOs"),
                ),
                draft("Stay on Postgres", decision, vec![]),
                draft("Remove /v1/invoices", task, vec![]),
                draft("mobile uses invoice.paid", link, vec![]),
                draft("Colours", rule("Red.", &mobile), vec![]),
            ])
            .await;
        let none = s.store.apply_drop(&id, &s.stamp(&id).await).await;
        assert!(none.unwrap_err().to_string().contains("Accept a proposal"));

        let last = s.store.list_proposals(&id).await.unwrap().remove(5);
        s.store.accept_open_proposals(&id).await.unwrap();
        s.store
            .decide_proposal(&last.id, ProposalState::Open)
            .await
            .unwrap();
        let stamp = s.stamp(&id).await;
        let after = s.store.apply_drop(&id, &stamp).await.unwrap();
        // One proposal still waits, so what was dropped is still there.
        assert_eq!((after.state, after.open), (InboxState::ToReview, 1));
        assert_eq!(s.store.drop_material(&id).await.unwrap().len(), 1);

        let items = s.store.list_library(&s.workspace).await.unwrap();
        let java = items.iter().find(|i| i.id == s.java).unwrap();
        assert_eq!(java.body.text(), Some("Use records for DTOs.\n"));
        assert_eq!(java.used_by, Some(vec![billing.clone()]));
        let money = items.iter().find(|i| i.name == "Money").unwrap();
        assert_eq!(money.used_by, Some(vec![billing.clone()]));
        assert_eq!(items.len(), 2);
        for project in [&billing, &mobile] {
            let decided = s.store.list_decisions(project).await.unwrap();
            assert_eq!(decided[0].title, "Stay on Postgres");
            assert_eq!(decided[0].created_by, DecisionAuthor::User);
        }
        let drafts = s.store.list_task_drafts(&billing).await.unwrap();
        assert_eq!(drafts[0].done_when, ["It answers 404."]);
        assert!(s.store.list_tasks(&billing).await.unwrap().is_empty());
        let links = s.store.list_project_links(&s.workspace).await.unwrap();
        assert_eq!((&links[0].from_id, &links[0].to_id), (&billing, &mobile));
        assert_eq!(links[0].note, "mobile uses invoice.paid");

        // Applying again does nothing twice, and the last decision ends it.
        assert!(s.store.apply_drop(&id, &stamp).await.is_err());
        s.store
            .decide_proposal(&last.id, ProposalState::Rejected)
            .await
            .unwrap();
        assert_eq!(s.store.get_drop(&id).await.unwrap().state, InboxState::Done);
        assert!(s.store.drop_material(&id).await.unwrap().is_empty());
        // Somebody who thinks again can still take it.
        s.store
            .decide_proposal(&last.id, ProposalState::Accepted)
            .await
            .unwrap();
        let done = s.store.apply_drop(&id, &s.stamp(&id).await).await.unwrap();
        assert_eq!((done.state, s.names().await.len()), (InboxState::Done, 3));
    }

    #[tokio::test]
    async fn an_item_goes_only_as_it_was_read() {
        let s = Setup::new().await;
        let twin = ItemDraft {
            name: "Java".into(),
            used_by: Some(vec![s.billing.clone()]),
            body: body("Use records."),
        };
        let twin = s
            .store
            .create_library_item(&s.workspace, twin)
            .await
            .unwrap();
        let mut merge = draft("Java once", Addition::Nothing, s.edit("BigDecimal", "long"));
        merge.removes = vec![Removal {
            item_id: twin.id.clone(),
            version: twin.version,
            stays_id: s.java.clone(),
            stays_text: "Use records.\nUse BigDecimal.".into(),
        }];
        let id = s.dropped(&[merge]).await;
        s.store.accept_open_proposals(&id).await.unwrap();
        let before = s.stamp(&id).await;
        let newer = ItemDraft {
            name: twin.name.clone(),
            used_by: twin.used_by.clone(),
            body: body("Use records. Never use Lombok."),
        };
        s.store
            .update_library_item(&twin.id, twin.version, newer)
            .await
            .unwrap();
        for stamp in [before, s.stamp(&id).await] {
            assert!(s.store.apply_drop(&id, &stamp).await.is_err());
        }
        assert_eq!(s.names().await.len(), 2);
        let look = s.store.review_drop(&id).await.unwrap().proposals.remove(0);
        assert!(look.problem.unwrap().contains("was changed since"));
    }

    #[tokio::test]
    async fn one_that_does_not_fit_stops_all_of_them() {
        let s = Setup::new().await;
        let id = s
            .dropped(&[
                draft("Money", rule("Minor units.", &s.billing), vec![]),
                draft(
                    "Decimals",
                    Addition::Nothing,
                    s.edit("Use BigDecimal.", "Use long."),
                ),
            ])
            .await;
        s.store.accept_open_proposals(&id).await.unwrap();
        let seen = s.stamp(&id).await;
        let java = ItemDraft {
            name: "Java style".into(),
            used_by: None,
            body: body("Use records."),
        };
        s.store.update_library_item(&s.java, 1, java).await.unwrap();

        // The user has seen something else.
        let why = s.store.apply_drop(&id, &seen).await.unwrap_err();
        assert!(why.to_string().contains("Look at it again"), "{why}");
        let review = s.store.review_drop(&id).await.unwrap();
        assert!(review.proposals[1].problem.is_some());
        let why = s.store.apply_drop(&id, &review.stamp).await.unwrap_err();
        assert!(
            why.to_string().contains("\"Decimals\" cannot be applied"),
            "{why}"
        );
        assert_eq!(s.names().await, [("Java style".into(), 2)]);
        let open = s.store.list_proposals(&id).await.unwrap();
        assert!(open.iter().all(|p| p.state == ProposalState::Accepted));

        s.store
            .decide_proposal(&open[1].id, ProposalState::Rejected)
            .await
            .unwrap();
        let done = s.store.apply_drop(&id, &s.stamp(&id).await).await.unwrap();
        assert_eq!((done.state, s.names().await.len()), (InboxState::Done, 2));
        assert!(matches!(
            s.store.review_drop("gone").await,
            Err(StoreError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn the_library_can_be_seen_as_it_would_be() {
        let s = Setup::new().await;
        let id = s
            .dropped(&[
                draft(
                    "Money",
                    rule("Minor units.", &s.billing),
                    s.edit("Use BigDecimal.", ""),
                ),
                draft("Colours", rule("Red.", &s.mobile), vec![]),
                draft("Lost", rule("x", "gone"), vec![]),
            ])
            .await;
        s.store.accept_open_proposals(&id).await.unwrap();
        let after = s.store.list_proposals(&id).await.unwrap();
        // One that does not fit would only stop the others.
        assert_eq!(after[2].state, ProposalState::Open);
        s.store
            .decide_proposal(&after[1].id, ProposalState::Rejected)
            .await
            .unwrap();
        let would_be = s.store.library_after_drop(&id).await.unwrap();
        let texts: Vec<_> = would_be.iter().filter_map(|i| i.body.text()).collect();
        assert_eq!(texts, ["Use records.\n", "Minor units."]);
        assert_eq!(s.names().await, [("Java style".into(), 1)]);
    }

    #[tokio::test]
    async fn a_draft_goes_when_somebody_deletes_it_or_when_it_is_planned() {
        let s = Setup::new().await;
        let task = |title: &str| {
            let adds = Addition::Task {
                project_id: s.billing.clone(),
                description: String::new(),
                done_when: vec![],
            };
            draft(title, adds, vec![])
        };
        let id = s
            .dropped(&[task("Remove /v1"), task("Sort invoices"), task("Remove")])
            .await;
        s.store.accept_open_proposals(&id).await.unwrap();
        s.store.apply_drop(&id, &s.stamp(&id).await).await.unwrap();
        let all = s.store.list_task_drafts(&s.billing).await.unwrap();
        s.store.delete_task_draft(&all[1].id).await.unwrap();
        let gone = s.store.delete_task_draft(&all[1].id).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));

        let mut tx = s.store.begin_write().await.unwrap();
        let request = "Something else first\n\nRemove /v1 \nBefore February.";
        forget_planned_drafts(&mut tx, &s.mobile, request)
            .await
            .unwrap();
        forget_planned_drafts(&mut tx, &s.billing, request)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let left = s.store.list_task_drafts(&s.billing).await.unwrap();
        let left: Vec<_> = left.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(left, ["Remove"]);
    }

    #[tokio::test]
    async fn of_two_drafts_with_one_title_only_the_planned_one_goes() {
        let s = Setup::new().await;
        let task = |description: &str| {
            let adds = Addition::Task {
                project_id: s.billing.clone(),
                description: description.into(),
                done_when: vec![],
            };
            draft("Sort invoices", adds, vec![])
        };
        let id = s.dropped(&[task("By date."), task("By name.")]).await;
        s.store.accept_open_proposals(&id).await.unwrap();
        s.store.apply_drop(&id, &s.stamp(&id).await).await.unwrap();
        let mut tx = s.store.begin_write().await.unwrap();
        forget_planned_drafts(&mut tx, &s.billing, "Sort invoices\n\nBy name.")
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let left = s.store.list_task_drafts(&s.billing).await.unwrap();
        let left: Vec<_> = left.iter().map(|d| d.description.as_str()).collect();
        assert_eq!(left, ["By date."]);
    }

    #[tokio::test]
    async fn two_clicks_apply_once() {
        let s = Setup::new().await;
        let id = s
            .dropped(&[draft("Money", rule("Minor units.", &s.billing), vec![])])
            .await;
        s.store.accept_open_proposals(&id).await.unwrap();
        let stamp = s.stamp(&id).await;
        let click = || s.store.apply_drop(&id, &stamp);
        let (one, two) = tokio::join!(click(), click());
        assert!(one.is_ok() != two.is_ok());
        assert_eq!(s.names().await.len(), 2);
    }
}
