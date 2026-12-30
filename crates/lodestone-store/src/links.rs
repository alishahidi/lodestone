//! Links between the projects of a workspace, with their contract notes and the tasks that touch them.

use lodestone_domain::links::check_note;
use lodestone_domain::{LinkDraft, LinkKind, LinkedTask, ProjectLink};
use sqlx::SqliteConnection;

use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

impl Store {
    /// How the projects of a workspace depend on each other, oldest first.
    pub async fn list_project_links(&self, workspace_id: &str) -> StoreResult<Vec<ProjectLink>> {
        let mut tx = self.pool.begin().await?;
        read_links(&mut tx, workspace_id).await
    }

    /// Adds a link between two projects of one workspace.
    pub async fn create_link(&self, draft: LinkDraft) -> StoreResult<ProjectLink> {
        let mut tx = self.begin_write().await?;
        let link = add_link(&mut tx, draft).await?;
        tx.commit().await?;
        Ok(link)
    }

    /// Changes a link, with its contract note and the tasks that touch it.
    pub async fn update_link(&self, id: &str, draft: LinkDraft) -> StoreResult<ProjectLink> {
        let draft = draft.checked().map_err(StoreError::Invalid)?;
        let mut tx = self.begin_write().await?;
        let before = sqlx::query_scalar!(
            "SELECT p.workspace_id FROM project_links l JOIN projects p ON p.id = l.from_id WHERE l.id = ?",
            id
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| StoreError::not_found("link", id))?;
        let workspace_id = check_place(&mut tx, id, &draft).await?;
        if workspace_id != before {
            return Err(other_workspace());
        }
        let kind = draft.kind.as_str();
        // Between other projects, or of another kind, nothing is known about it yet.
        sqlx::query!("DELETE FROM link_calls WHERE link_id = ? AND NOT EXISTS (SELECT 1 FROM project_links l WHERE l.id = link_calls.link_id AND l.from_id = ? AND l.to_id = ? AND l.kind = ?)", id, draft.from_id, draft.to_id, kind)
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE project_links SET from_id = ?, to_id = ?, kind = ?, title = ?, note = ? WHERE id = ?",
            draft.from_id,
            draft.to_id,
            kind,
            draft.title,
            draft.note,
            id
        )
        .execute(&mut *tx)
        .await?;
        set_tasks(&mut tx, id, &draft).await?;
        let link = read_link(&mut tx, &workspace_id, id).await?;
        tx.commit().await?;
        Ok(link)
    }

    /// Deletes a link. The projects and their tasks stay as they are.
    pub async fn delete_link(&self, id: &str) -> StoreResult<()> {
        let done = sqlx::query!("DELETE FROM project_links WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("link", id));
        }
        Ok(())
    }
}

/// See [`Store::create_link`].
pub(crate) async fn add_link(
    tx: &mut SqliteConnection,
    draft: LinkDraft,
) -> StoreResult<ProjectLink> {
    let draft = draft.checked().map_err(StoreError::Invalid)?;
    let id = new_id();
    let workspace_id = check_place(tx, &id, &draft).await?;
    insert_link(tx, &id, &draft).await?;
    set_tasks(tx, &id, &draft).await?;
    read_link(tx, &workspace_id, &id).await
}

/// See [`Store::list_project_links`]. Several are made in one moment, and their ids do not say which was first.
pub(crate) async fn read_links(
    tx: &mut SqliteConnection,
    workspace_id: &str,
) -> StoreResult<Vec<ProjectLink>> {
    let rows = sqlx::query!(
        "SELECT l.id, l.from_id, l.to_id, l.kind, l.title, l.note, l.created_at FROM project_links l
         JOIN projects p ON p.id = l.from_id WHERE p.workspace_id = ? ORDER BY l.created_at, l.rowid",
        workspace_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut links = Vec::with_capacity(rows.len());
    for r in rows {
        links.push(ProjectLink {
            kind: parse::<LinkKind>(&r.kind)?,
            tasks: read_tasks(tx, &r.id).await?,
            id: r.id,
            from_id: r.from_id,
            to_id: r.to_id,
            title: r.title,
            note: r.note,
            created_at: r.created_at,
        });
    }
    Ok(links)
}

async fn read_link(
    tx: &mut SqliteConnection,
    workspace_id: &str,
    id: &str,
) -> StoreResult<ProjectLink> {
    let links = read_links(tx, workspace_id).await?;
    let link = links.into_iter().find(|l| l.id == id);
    link.ok_or_else(|| StoreError::not_found("link", id))
}

async fn read_tasks(tx: &mut SqliteConnection, link_id: &str) -> StoreResult<Vec<LinkedTask>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.project_id, k.task_key AS "key!: String", t.title, t.status FROM project_link_tasks l
         JOIN tasks t ON t.id = l.task_id JOIN task_keys k ON k.task_id = t.id JOIN projects p ON p.id = t.project_id
         WHERE l.link_id = ? ORDER BY p.name, p.id, t.number"#,
        link_id
    )
    .fetch_all(tx)
    .await?;
    let tasks = rows.into_iter().map(|r| {
        Ok(LinkedTask {
            id: r.id,
            project_id: r.project_id,
            key: r.key,
            title: r.title,
            status: parse(&r.status)?,
        })
    });
    tasks.collect()
}

fn other_workspace() -> StoreError {
    StoreError::Invalid("A link stays in one workspace. Choose two projects of this one.".into())
}

/// The workspace of a link that fits between its projects and beside the other links.
async fn check_place(
    tx: &mut SqliteConnection,
    id: &str,
    draft: &LinkDraft,
) -> StoreResult<String> {
    let mut workspaces = Vec::with_capacity(2);
    for project in [&draft.from_id, &draft.to_id] {
        let found = sqlx::query_scalar!("SELECT workspace_id FROM projects WHERE id = ?", project)
            .fetch_optional(&mut *tx)
            .await?;
        workspaces.push(found.ok_or_else(|| StoreError::not_found("project", project))?);
    }
    if workspaces[0] != workspaces[1] {
        return Err(other_workspace());
    }
    let kind = draft.kind.as_str();
    let titles = sqlx::query_scalar!(
        "SELECT title FROM project_links WHERE from_id = ? AND to_id = ? AND kind = ? AND id <> ?",
        draft.from_id,
        draft.to_id,
        kind,
        id
    )
    .fetch_all(tx)
    .await?;
    let title = draft.title.to_lowercase();
    if titles.iter().any(|t| t.to_lowercase() == title) {
        let why = format!(
            "These projects have a link about \"{}\" already.",
            draft.title
        );
        return Err(StoreError::Invalid(why));
    }
    Ok(workspaces.remove(0))
}

/// Adds a link that the user accepted in the Inbox. When the same one is there, that one gets the note too, below its
/// own: nothing that somebody wrote is lost, and one double does not stop the rest.
pub(crate) async fn add_accepted_link(
    tx: &mut SqliteConnection,
    id: &str,
    draft: &LinkDraft,
) -> StoreResult<()> {
    let kind = draft.kind.as_str();
    let same = sqlx::query!(
        "SELECT id, title, note FROM project_links WHERE from_id = ? AND to_id = ? AND kind = ? ORDER BY created_at, rowid",
        draft.from_id,
        draft.to_id,
        kind
    )
    .fetch_all(&mut *tx)
    .await?;
    let title = draft.title.trim().to_lowercase();
    let Some(link) = same.into_iter().find(|l| l.title.to_lowercase() == title) else {
        return insert_link(tx, id, draft).await;
    };
    let new = draft.note.trim();
    if link.note.contains(new) {
        return Ok(());
    }
    let note = format!("{}\n\n{new}", link.note);
    let note = note.trim();
    check_note(note).map_err(|why| {
        let title = &link.title;
        StoreError::Invalid(format!(
            "There is a link about \"{title}\" already, and it has no room for both notes. {why}"
        ))
    })?;
    sqlx::query!(
        "UPDATE project_links SET note = ? WHERE id = ?",
        note,
        link.id
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// Writes a link as it is. Its tasks are not set, and nothing is checked.
async fn insert_link(tx: &mut SqliteConnection, id: &str, draft: &LinkDraft) -> StoreResult<()> {
    let (kind, now) = (draft.kind.as_str(), now_ms());
    sqlx::query!(
        "INSERT INTO project_links (id, from_id, to_id, kind, title, note, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        draft.from_id,
        draft.to_id,
        kind,
        draft.title,
        draft.note,
        now
    )
    .execute(tx)
    .await?;
    Ok(())
}

async fn set_tasks(tx: &mut SqliteConnection, id: &str, draft: &LinkDraft) -> StoreResult<()> {
    sqlx::query!("DELETE FROM project_link_tasks WHERE link_id = ?", id)
        .execute(&mut *tx)
        .await?;
    for task_id in &draft.task_ids {
        let added = sqlx::query!(
            "INSERT INTO project_link_tasks (link_id, task_id)
             SELECT ?, id FROM tasks WHERE id = ? AND project_id IN (?, ?)",
            id,
            task_id,
            draft.from_id,
            draft.to_id
        )
        .execute(&mut *tx)
        .await?;
        if added.rows_affected() == 0 {
            let why = "Only a task of one of the two projects can touch their link. Choose the tasks again.";
            return Err(StoreError::Invalid(why.into()));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use lodestone_domain::{LinkDraft, LinkKind, ProjectLink, ProjectSettings};

    use crate::test_util::temp_store;
    use crate::{new_id, NewProject, NewTask, Store};

    /// Two projects of one workspace.
    pub(crate) struct Setup {
        pub(crate) store: Store,
        _dir: tempfile::TempDir,
        pub(crate) workspace: String,
        pub(crate) billing: String,
        pub(crate) web: String,
    }

    impl Setup {
        pub(crate) async fn new() -> Self {
            let (store, dir) = temp_store().await;
            let workspace = store.create_workspace("Acme", "").await.unwrap().id;
            let billing = project(&store, &workspace, "billing-api").await;
            let web = project(&store, &workspace, "web-app").await;
            Self {
                store,
                _dir: dir,
                workspace,
                billing,
                web,
            }
        }

        pub(crate) fn draft(&self, title: &str) -> LinkDraft {
            LinkDraft {
                from_id: self.billing.clone(),
                to_id: self.web.clone(),
                kind: LinkKind::Api,
                title: title.into(),
                note: "GET /invoices is paged, 50 per page.".into(),
                task_ids: vec![],
            }
        }

        pub(crate) async fn links(&self) -> Vec<ProjectLink> {
            self.store
                .list_project_links(&self.workspace)
                .await
                .unwrap()
        }

        pub(crate) async fn task(&self, project: &str, title: &str) -> String {
            let task = NewTask {
                project_id: project.into(),
                title: title.into(),
                ..Default::default()
            };
            self.store.create_task(&task).await.unwrap().id
        }
    }

    pub(crate) async fn project(store: &Store, workspace: &str, name: &str) -> String {
        let project = NewProject {
            workspace_id: workspace.into(),
            name: name.into(),
            root_path: format!("/tmp/{}", new_id()),
            stack_hint: String::new(),
            settings: ProjectSettings::default(),
        };
        store.create_project(&project).await.unwrap().id
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{LinkDraft, LinkKind, TaskStatus};

    use super::testing::{project, Setup};
    use crate::StoreError;

    fn why(error: StoreError) -> String {
        match error {
            StoreError::Invalid(why) => why,
            other => panic!("not refused, but {other}"),
        }
    }

    #[tokio::test]
    async fn a_link_is_added_changed_and_deleted() {
        let s = Setup::new().await;
        let added = s.store.create_link(s.draft(" Invoices ")).await.unwrap();
        assert_eq!(
            (added.title.as_str(), added.kind),
            ("Invoices", LinkKind::Api)
        );
        assert_eq!(s.links().await, std::slice::from_ref(&added));

        let turned = LinkDraft {
            from_id: s.web.clone(),
            to_id: s.billing.clone(),
            kind: LinkKind::Events,
            note: String::new(),
            ..s.draft("cart.closed")
        };
        let changed = s.store.update_link(&added.id, turned).await.unwrap();
        assert_eq!((&changed.from_id, &changed.to_id), (&s.web, &s.billing));
        assert_eq!(
            (changed.kind, changed.note.as_str()),
            (LinkKind::Events, "")
        );
        assert_eq!(changed.created_at, added.created_at);
        assert_eq!(s.links().await, [changed]);

        s.store.delete_link(&added.id).await.unwrap();
        assert!(s.links().await.is_empty());
        let gone = s.store.delete_link(&added.id).await.unwrap_err();
        assert!(matches!(gone, StoreError::NotFound { entity: "link", .. }));
        let gone = s.store.update_link(&added.id, s.draft("x")).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }

    #[tokio::test]
    async fn a_link_stays_in_one_workspace() {
        let s = Setup::new().await;
        let other = s.store.create_workspace("Other", "").await.unwrap().id;
        let far = project(&s.store, &other, "far").await;
        let link = s.store.create_link(s.draft("Invoices")).await.unwrap();
        let out = LinkDraft {
            to_id: far.clone(),
            ..s.draft("Orders")
        };
        let refused = s.store.create_link(out.clone()).await.unwrap_err();
        assert!(why(refused).contains("one workspace"));
        let refused = s.store.update_link(&link.id, out).await.unwrap_err();
        assert!(why(refused).contains("one workspace"));
        let nowhere = LinkDraft {
            to_id: "gone".into(),
            ..s.draft("Orders")
        };
        let refused = s.store.create_link(nowhere).await.unwrap_err();
        assert!(matches!(
            refused,
            StoreError::NotFound {
                entity: "project",
                ..
            }
        ));
        assert_eq!(s.links().await, std::slice::from_ref(&link));

        // Two that belong together, but not to the workspace of the link.
        let near = project(&s.store, &other, "near").await;
        let moved = LinkDraft {
            from_id: near,
            to_id: far,
            ..s.draft("Orders")
        };
        let refused = s.store.update_link(&link.id, moved).await.unwrap_err();
        assert!(why(refused).contains("one workspace"));
    }

    #[tokio::test]
    async fn the_same_link_is_there_once() {
        let s = Setup::new().await;
        let first = s.store.create_link(s.draft("Invoices")).await.unwrap();
        let twin = s.store.create_link(s.draft("INVOICES")).await.unwrap_err();
        assert!(why(twin).contains("already"));
        let events = LinkDraft {
            kind: LinkKind::Events,
            ..s.draft("Invoices")
        };
        s.store.create_link(events).await.unwrap();
        let second = s.store.create_link(s.draft("Orders")).await.unwrap();
        let twin = s.store.update_link(&second.id, s.draft("Invoices")).await;
        assert!(why(twin.unwrap_err()).contains("already"));
        // Its own name is no other link.
        s.store
            .update_link(&first.id, s.draft("invoices"))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_tasks_that_touch_a_link_are_of_its_projects() {
        let s = Setup::new().await;
        let (web, billing) = (
            s.task(&s.web, "Show").await,
            s.task(&s.billing, "Page").await,
        );
        let draft = LinkDraft {
            task_ids: vec![web.clone(), billing.clone()],
            ..s.draft("Invoices")
        };
        let link = s.store.create_link(draft.clone()).await.unwrap();
        let shown: Vec<_> = link
            .tasks
            .iter()
            .map(|t| (t.key.as_str(), t.status))
            .collect();
        assert_eq!(
            shown,
            [("BIL-1", TaskStatus::Todo), ("WEB-1", TaskStatus::Todo)]
        );
        assert_eq!(s.links().await, std::slice::from_ref(&link));

        let mobile = project(&s.store, &s.workspace, "mobile").await;
        let strange = LinkDraft {
            task_ids: vec![s.task(&mobile, "Other").await],
            ..s.draft("Invoices")
        };
        let refused = s.store.update_link(&link.id, strange).await.unwrap_err();
        assert!(why(refused).contains("task"));
        assert_eq!(s.links().await, std::slice::from_ref(&link));

        // A task that is deleted leaves the link.
        s.store.delete_task(&web).await.unwrap();
        let left = LinkDraft {
            task_ids: vec![billing.clone()],
            ..draft
        };
        assert_eq!(s.links().await[0].tasks[0].id, billing);
        let link = s.store.update_link(&link.id, left).await.unwrap();
        assert_eq!(link.tasks.len(), 1);
        let none = s.store.update_link(&link.id, s.draft("Invoices")).await;
        assert!(none.unwrap().tasks.is_empty());
    }

    #[tokio::test]
    async fn links_go_with_their_project() {
        let s = Setup::new().await;
        s.store.create_link(s.draft("Invoices")).await.unwrap();
        s.store.delete_project(&s.web).await.unwrap();
        assert!(s.links().await.is_empty());
    }
}
