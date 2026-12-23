//! The library of a workspace: its items, their versions, and which instructions win.

use std::collections::HashMap;

use lodestone_domain::library::{default_order, is_whole_order};
use lodestone_domain::{InstructionSource, ItemBody, LibraryItem, LibraryKind};
use serde::Serialize;
use serde_json::json;
use sqlx::SqliteConnection;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::{from_json, to_json};
use crate::{new_id, now_ms, valid_name, Store, StoreError, StoreResult};

/// What the user writes about an item.
#[derive(Debug, Clone)]
pub struct ItemDraft {
    /// Name.
    pub name: String,
    /// The projects that use it. `None` means every one. Counts only for an item of the workspace.
    pub used_by: Option<Vec<String>>,
    /// What it says.
    pub body: ItemBody,
}

/// One version of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemVersion {
    /// Version number.
    pub version: i64,
    /// Its name then.
    pub name: String,
    /// What it said.
    pub body: ItemBody,
    /// When it was saved.
    pub created_at: i64,
}

/// Where an item is: its workspace, its project if it is only for one, and what it replaces there.
pub(crate) struct Place<'a> {
    pub(crate) workspace_id: &'a str,
    pub(crate) project_id: Option<&'a str>,
    pub(crate) overrides_id: Option<&'a str>,
}

struct ItemRow {
    id: String,
    workspace_id: String,
    project_id: Option<String>,
    overrides_id: Option<String>,
    source_id: Option<String>,
    name: String,
    enabled: bool,
    everywhere: bool,
    body: String,
    version: i64,
    created_at: i64,
    updated_at: i64,
}

impl ItemRow {
    fn into_item(self, projects: Vec<String>) -> StoreResult<LibraryItem> {
        Ok(LibraryItem {
            id: self.id,
            workspace_id: self.workspace_id,
            project_id: self.project_id,
            overrides_id: self.overrides_id,
            source_id: self.source_id,
            name: self.name,
            enabled: self.enabled,
            used_by: (!self.everywhere).then_some(projects),
            body: from_json("library_items.body", &self.body)?,
            version: self.version,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

impl Store {
    /// Adds an item to the library of a workspace.
    pub async fn create_library_item(
        &self,
        workspace_id: &str,
        draft: ItemDraft,
    ) -> StoreResult<LibraryItem> {
        self.get_workspace(workspace_id).await?;
        let place = Place {
            workspace_id,
            project_id: None,
            overrides_id: None,
        };
        self.insert_item(place, draft).await
    }

    /// Adds an item that only one project has.
    pub async fn create_project_item(
        &self,
        project_id: &str,
        draft: ItemDraft,
    ) -> StoreResult<LibraryItem> {
        let project = self.get_project(project_id).await?;
        let place = Place {
            workspace_id: &project.workspace_id,
            project_id: Some(project_id),
            overrides_id: None,
        };
        self.insert_item(place, draft).await
    }

    /// Gives a project its own version of an item of the workspace. The name stays the same.
    pub async fn override_library_item(
        &self,
        item_id: &str,
        project_id: &str,
        body: ItemBody,
    ) -> StoreResult<LibraryItem> {
        let original = self.get_library_item(item_id).await?;
        let project = self.get_project(project_id).await?;
        if original.project_id.is_some() || original.workspace_id != project.workspace_id {
            let why = "Only an item of the project's own workspace can be changed for it.";
            return Err(StoreError::Invalid(why.into()));
        }
        if original.body.kind() != body.kind() {
            return Err(other_kind());
        }
        let place = Place {
            workspace_id: &project.workspace_id,
            project_id: Some(project_id),
            overrides_id: Some(item_id),
        };
        let draft = ItemDraft {
            name: original.name,
            used_by: None,
            body,
        };
        self.insert_item(place, draft).await
    }

    async fn insert_item(&self, place: Place<'_>, draft: ItemDraft) -> StoreResult<LibraryItem> {
        let mut tx = self.begin_write().await?;
        let id = insert(&mut tx, &place, draft).await?;
        tx.commit().await?;
        self.get_library_item(&id).await
    }

    /// Changes an item. `version` is the one that the user saw: when somebody else changed it since,
    /// nothing is saved. An override keeps the name of what it replaces.
    pub async fn update_library_item(
        &self,
        id: &str,
        version: i64,
        draft: ItemDraft,
    ) -> StoreResult<LibraryItem> {
        let mut tx = self.begin_write().await?;
        update(&mut tx, id, version, draft).await?;
        tx.commit().await?;
        self.get_library_item(id).await
    }

    /// Switches an item on or off.
    pub async fn set_library_item_enabled(&self, id: &str, enabled: bool) -> StoreResult<()> {
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE library_items SET enabled = ?, updated_at = ? WHERE id = ?",
            enabled,
            now,
            id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("library item", id));
        }
        Ok(())
    }

    /// Deletes an item with its versions. What replaced it in a project stays there: somebody wrote
    /// it for that project.
    pub async fn delete_library_item(&self, id: &str) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        delete(&mut tx, id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Loads one item.
    pub async fn get_library_item(&self, id: &str) -> StoreResult<LibraryItem> {
        let mut connection = self.pool.acquire().await?;
        read_item(&mut connection, id).await
    }

    /// Every item of a workspace, also those of its projects, by kind and name. For what counts in
    /// one project see [`in_project`](lodestone_domain::library::in_project).
    pub async fn list_library(&self, workspace_id: &str) -> StoreResult<Vec<LibraryItem>> {
        // One moment for both, so that no item is seen without its projects.
        let mut tx = self.pool.begin().await?;
        read_library(&mut tx, workspace_id).await
    }

    /// The versions of an item, newest first.
    pub async fn list_library_item_versions(&self, id: &str) -> StoreResult<Vec<ItemVersion>> {
        let rows = sqlx::query!(
            "SELECT version, name, body, created_at FROM library_item_versions
             WHERE item_id = ? ORDER BY version DESC",
            id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(ItemVersion {
                    version: r.version,
                    name: r.name,
                    body: from_json("library_item_versions.body", &r.body)?,
                    created_at: r.created_at,
                })
            })
            .collect()
    }

    /// Which source of instructions wins in a workspace, the strongest first.
    pub async fn instruction_order(
        &self,
        workspace_id: &str,
    ) -> StoreResult<Vec<InstructionSource>> {
        let row = sqlx::query!(
            "SELECT instruction_order FROM workspaces WHERE id = ?",
            workspace_id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("workspace", workspace_id))?;
        match row.instruction_order {
            Some(raw) => from_json("workspaces.instruction_order", &raw),
            None => Ok(default_order()),
        }
    }

    /// Changes which source of instructions wins.
    pub async fn set_instruction_order(
        &self,
        workspace_id: &str,
        order: &[InstructionSource],
    ) -> StoreResult<()> {
        if !is_whole_order(order) {
            let why = "The order must name every source once.";
            return Err(StoreError::Invalid(why.into()));
        }
        let raw = to_json("workspaces.instruction_order", order)?;
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE workspaces SET instruction_order = ?, updated_at = ? WHERE id = ?",
            raw,
            now,
            workspace_id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("workspace", workspace_id));
        }
        Ok(())
    }
}

fn other_kind() -> StoreError {
    StoreError::Invalid("An item of the library cannot become another kind.".into())
}

/// The name, the name of the file and the body as they are kept.
fn checked(name: &str, body: ItemBody) -> StoreResult<(String, String, ItemBody)> {
    let name = valid_name("Item", name)?;
    let slug = body.slug_for(&name).map_err(StoreError::Invalid)?;
    let body = body.checked().map_err(StoreError::Invalid)?;
    Ok((name, slug, body))
}

/// Adds an item, and gives its id.
pub(crate) async fn insert(
    tx: &mut SqliteConnection,
    place: &Place<'_>,
    draft: ItemDraft,
) -> StoreResult<String> {
    let (name, slug, body) = checked(&draft.name, draft.body)?;
    let (id, now) = (new_id(), now_ms());
    let raw = to_json("library_items.body", &body)?;
    let kind = body.kind().as_str();
    let everywhere = place.project_id.is_some() || draft.used_by.is_none();
    refuse_same_name(tx, place, &id, body.kind(), &name, &slug).await?;
    sqlx::query!(
        "INSERT INTO library_items (id, workspace_id, project_id, overrides_id, kind, name, slug,
            everywhere, body, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        place.workspace_id,
        place.project_id,
        place.overrides_id,
        kind,
        name,
        slug,
        everywhere,
        raw,
        now,
        now
    )
    .execute(&mut *tx)
    .await?;
    if !everywhere {
        let projects = draft.used_by.unwrap_or_default();
        set_projects(tx, &id, place.workspace_id, &projects).await?;
    }
    insert_version(tx, &id, 1, &name, &raw, now).await?;
    insert_event(tx, &changed("created", &id, place, kind, &name)).await?;
    Ok(id)
}

/// See [`Store::update_library_item`].
pub(crate) async fn update(
    tx: &mut SqliteConnection,
    id: &str,
    version: i64,
    draft: ItemDraft,
) -> StoreResult<()> {
    let (name, slug, body) = checked(&draft.name, draft.body)?;
    let raw = to_json("library_items.body", &body)?;
    let now = now_ms();
    // Read inside the transaction, so that nothing changes between the check and the change.
    let old = read_item(tx, id).await?;
    if old.version != version {
        let why = "This was changed in the meantime. Look at the newest version first.";
        return Err(StoreError::Invalid(why.into()));
    }
    if old.body.kind() != body.kind() {
        return Err(other_kind());
    }
    if old.overrides_id.is_some() && old.name != name {
        let why = "This replaces an item of the workspace, so it keeps that name.";
        return Err(StoreError::Invalid(why.into()));
    }
    let place = Place {
        workspace_id: &old.workspace_id,
        project_id: old.project_id.as_deref(),
        overrides_id: old.overrides_id.as_deref(),
    };
    if old.project_id.is_none() {
        let everywhere = draft.used_by.is_none();
        sqlx::query!(
            "UPDATE library_items SET everywhere = ?, updated_at = ? WHERE id = ?",
            everywhere,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        let projects = draft.used_by.clone().unwrap_or_default();
        set_projects(tx, id, &old.workspace_id, &projects).await?;
    }
    if (&old.name, &old.body) != (&name, &body) {
        refuse_same_name(tx, &place, id, body.kind(), &name, &slug).await?;
        let version = old.version + 1;
        sqlx::query!(
            "UPDATE library_items SET name = ?, slug = ?, body = ?, version = ?, updated_at = ?
             WHERE id = ?",
            name,
            slug,
            raw,
            version,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        insert_version(tx, id, version, &name, &raw, now).await?;
        // What replaces it in a project goes on doing so under the new name.
        sqlx::query!(
            "UPDATE library_items SET name = ?, slug = ? WHERE overrides_id = ?",
            name,
            slug,
            id
        )
        .execute(&mut *tx)
        .await?;
        let kind = body.kind().as_str();
        insert_event(tx, &changed("changed", id, &place, kind, &name)).await?;
    }
    Ok(())
}

/// See [`Store::list_library`]. Both of its questions need the same moment, so give it a transaction.
pub(crate) async fn read_library(
    connection: &mut SqliteConnection,
    workspace_id: &str,
) -> StoreResult<Vec<LibraryItem>> {
    let mut projects: HashMap<String, Vec<String>> = HashMap::new();
    let uses = sqlx::query!(
        "SELECT p.item_id, p.project_id FROM library_item_projects p
             JOIN library_items i ON i.id = p.item_id
             WHERE i.workspace_id = ? ORDER BY p.project_id",
        workspace_id
    )
    .fetch_all(&mut *connection)
    .await?;
    for used in uses {
        projects
            .entry(used.item_id)
            .or_default()
            .push(used.project_id);
    }
    let rows = sqlx::query_as!(
            ItemRow,
            r#"SELECT id, workspace_id, project_id, overrides_id, o.source_id AS "source_id?", i.name,
                enabled AS "enabled: bool", everywhere AS "everywhere: bool", i.body, version, created_at,
                updated_at
               FROM library_items i LEFT JOIN library_origins o ON o.item_id = i.id
               WHERE workspace_id = ? ORDER BY kind, i.name COLLATE NOCASE, id"#,
            workspace_id
        )
        .fetch_all(&mut *connection)
        .await?;
    rows.into_iter()
        .map(|row| {
            let projects = projects.remove(&row.id).unwrap_or_default();
            row.into_item(projects)
        })
        .collect()
}

pub(crate) async fn read_item(
    connection: &mut SqliteConnection,
    id: &str,
) -> StoreResult<LibraryItem> {
    let row = sqlx::query_as!(
        ItemRow,
        r#"SELECT id, workspace_id, project_id, overrides_id, o.source_id AS "source_id?", i.name,
            enabled AS "enabled: bool", everywhere AS "everywhere: bool", i.body, version, created_at,
            updated_at
           FROM library_items i LEFT JOIN library_origins o ON o.item_id = i.id WHERE id = ?"#,
        id
    )
    .fetch_optional(&mut *connection)
    .await?
    .ok_or_else(|| StoreError::not_found("library item", id))?;
    let projects = sqlx::query_scalar!(
        "SELECT project_id FROM library_item_projects WHERE item_id = ? ORDER BY project_id",
        id
    )
    .fetch_all(&mut *connection)
    .await?;
    row.into_item(projects)
}

/// See [`Store::delete_library_item`].
pub(crate) async fn delete(tx: &mut SqliteConnection, id: &str) -> StoreResult<()> {
    let old = read_item(tx, id).await?;
    sqlx::query!("DELETE FROM library_items WHERE id = ?", id)
        .execute(&mut *tx)
        .await?;
    let place = Place {
        workspace_id: &old.workspace_id,
        project_id: old.project_id.as_deref(),
        overrides_id: None,
    };
    let kind = old.body.kind().as_str();
    insert_event(tx, &changed("deleted", id, &place, kind, &old.name)).await?;
    Ok(())
}

/// Refuses a name whose file another item would write too, in any project. What an item replaces,
/// or is replaced by, has the same name on purpose.
async fn refuse_same_name(
    connection: &mut SqliteConnection,
    place: &Place<'_>,
    id: &str,
    kind: LibraryKind,
    name: &str,
    slug: &str,
) -> StoreResult<()> {
    // Claude Code calls both by one name, and a skill hides a command.
    let also = match kind {
        LibraryKind::Skill => LibraryKind::Command,
        LibraryKind::Command => LibraryKind::Skill,
        other => other,
    };
    let (kind, also) = (kind.as_str(), also.as_str());
    let same = sqlx::query!(
        r#"SELECT i.name, i.kind, p.name AS "project?"
           FROM library_items i LEFT JOIN projects p ON p.id = i.project_id
           WHERE i.workspace_id = ?1 AND i.kind IN (?2, ?3) AND i.slug = ?4 AND i.id != ?5
             AND (?6 IS NULL OR i.project_id IS NULL OR i.project_id = ?6)
             AND i.id IS NOT ?7 AND i.overrides_id IS NOT ?5
           LIMIT 1"#,
        place.workspace_id,
        kind,
        also,
        slug,
        id,
        place.project_id,
        place.overrides_id
    )
    .fetch_optional(connection)
    .await?;
    let Some(same) = same else { return Ok(()) };
    let owner = match same.project {
        Some(project) => format!("The project \"{project}\""),
        None => "The workspace".to_owned(),
    };
    let what = same.kind.replace('_', " ");
    Err(StoreError::Invalid(format!(
        "{owner} has \"{}\" ({what}) already. It would be the same file as \"{name}\".",
        same.name
    )))
}

/// Says which projects use an item. They must be of its workspace.
async fn set_projects(
    connection: &mut SqliteConnection,
    item_id: &str,
    workspace_id: &str,
    projects: &[String],
) -> StoreResult<()> {
    sqlx::query!(
        "DELETE FROM library_item_projects WHERE item_id = ?",
        item_id
    )
    .execute(&mut *connection)
    .await?;
    for project_id in projects {
        let known = sqlx::query_scalar!(
            "SELECT id FROM projects WHERE id = ? AND workspace_id = ?",
            project_id,
            workspace_id
        )
        .fetch_optional(&mut *connection)
        .await?;
        if known.is_none() {
            return Err(StoreError::not_found("project", project_id));
        }
        sqlx::query!(
            "INSERT OR IGNORE INTO library_item_projects (item_id, project_id) VALUES (?, ?)",
            item_id,
            project_id
        )
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

async fn insert_version(
    connection: &mut SqliteConnection,
    item_id: &str,
    version: i64,
    name: &str,
    body: &str,
    now: i64,
) -> StoreResult<()> {
    sqlx::query!(
        "INSERT INTO library_item_versions (item_id, version, name, body, created_at)
         VALUES (?, ?, ?, ?, ?)",
        item_id,
        version,
        name,
        body,
        now
    )
    .execute(connection)
    .await?;
    Ok(())
}

fn changed(action: &str, id: &str, place: &Place<'_>, kind: &str, name: &str) -> NewEvent {
    NewEvent::new(
        event_kinds::LIBRARY_CHANGED,
        place.project_id,
        None,
        json!({ "item_id": id, "action": action, "kind": kind, "name": name }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::NewProject;
    use lodestone_domain::library::in_project;
    use lodestone_domain::Project;

    fn rule(name: &str, text: &str) -> ItemDraft {
        ItemDraft {
            name: name.into(),
            used_by: None,
            body: ItemBody::Rule {
                paths: vec!["./src/**".into()],
                priority: 40,
                text: text.into(),
            },
        }
    }

    async fn second_project(store: &Store, first: &Project) -> Project {
        project_in(store, &first.workspace_id, "web-app").await
    }

    async fn project_in(store: &Store, workspace_id: &str, name: &str) -> Project {
        let project = NewProject {
            workspace_id: workspace_id.into(),
            name: name.into(),
            root_path: format!("/tmp/{name}"),
            stack_hint: String::new(),
            settings: Default::default(),
        };
        store.create_project(&project).await.unwrap()
    }

    fn why<T: std::fmt::Debug>(result: StoreResult<T>) -> String {
        match result {
            Err(StoreError::Invalid(why)) => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[tokio::test]
    async fn an_item_is_kept_with_every_version() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let ws = &project.workspace_id;
        let first = store
            .create_library_item(ws, rule(" Java style ", "Use records."))
            .await
            .unwrap();
        assert_eq!((first.name.as_str(), first.version), ("Java style", 1));
        let ItemBody::Rule { paths, .. } = &first.body else {
            panic!("not a rule");
        };
        assert_eq!(paths, &["src/**"]);

        let second = store
            .update_library_item(&first.id, 1, rule("Java", "Use records for DTOs."))
            .await
            .unwrap();
        assert_eq!((second.name.as_str(), second.version), ("Java", 2));
        // Nothing new is no new version.
        let same = rule("Java", "Use records for DTOs.");
        let same = store.update_library_item(&first.id, 2, same).await.unwrap();
        assert_eq!(same.version, 2);
        // Somebody who still sees the first version does not overwrite the second.
        let late = store
            .update_library_item(&first.id, 1, rule("Java", "Old words."))
            .await;
        assert!(why(late).contains("changed in the meantime"));

        let versions = store.list_library_item_versions(&first.id).await.unwrap();
        let names: Vec<_> = versions
            .iter()
            .map(|v| (v.version, v.name.as_str()))
            .collect();
        assert_eq!(names, [(2, "Java"), (1, "Java style")]);
        assert_eq!(versions[1].body, first.body);

        store.delete_library_item(&first.id).await.unwrap();
        assert!(store.list_library(ws).await.unwrap().is_empty());
        let left = store.list_library_item_versions(&first.id).await.unwrap();
        assert!(left.is_empty());
        let gone = store.delete_library_item(&first.id).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }

    #[tokio::test]
    async fn a_project_replaces_an_item_and_keeps_its_own_when_that_one_goes() {
        let (store, _dir) = temp_store().await;
        let api = seed_project(&store).await;
        let web = second_project(&store, &api).await;
        let ws = &api.workspace_id;
        let style = store
            .create_library_item(ws, rule("Java style", "Use records."))
            .await
            .unwrap();
        let own = rule("", "Use classes.").body;
        let own = store
            .override_library_item(&style.id, &api.id, own)
            .await
            .unwrap();
        assert_eq!(own.overrides_id.as_ref(), Some(&style.id));
        let twice = rule("", "Again.").body;
        let twice = store.override_library_item(&style.id, &api.id, twice).await;
        assert!(why(twice).contains("The project \"Gym\" has \"Java style\""));

        let ids = |items: &[LibraryItem], project: &Project| {
            let found = in_project(items, &project.id);
            found.iter().map(|i| i.id.clone()).collect::<Vec<_>>()
        };
        // The new name goes to both, so that they stay one file.
        store
            .update_library_item(&style.id, 1, rule("Java", "Use records."))
            .await
            .unwrap();
        let all = store.list_library(ws).await.unwrap();
        assert!(all.iter().all(|i| i.name == "Java"));
        assert_eq!(ids(&all, &api), std::slice::from_ref(&own.id));
        assert_eq!(ids(&all, &web), std::slice::from_ref(&style.id));
        let renamed = store
            .update_library_item(&own.id, 1, rule("Other", "Use classes."))
            .await;
        assert!(why(renamed).contains("keeps that name"));

        store.delete_library_item(&style.id).await.unwrap();
        let all = store.list_library(ws).await.unwrap();
        assert_eq!(ids(&all, &api), [own.id]);
        assert_eq!(all[0].overrides_id, None);
        assert!(ids(&all, &web).is_empty());
    }

    #[tokio::test]
    async fn two_items_cannot_be_the_same_file() {
        let (store, _dir) = temp_store().await;
        let api = seed_project(&store).await;
        let web = second_project(&store, &api).await;
        let ws = &api.workspace_id;
        store
            .create_library_item(ws, rule("Tests", "Test first."))
            .await
            .unwrap();
        let again = store.create_library_item(ws, rule("tests!", "x")).await;
        assert!(why(again).contains("The workspace has \"Tests\" (rule)"));
        let in_project = store.create_project_item(&api.id, rule("Tests", "x")).await;
        assert!(why(in_project).contains("The workspace has"));

        // Two projects can have the same name each, and then the workspace cannot.
        for project in [&api, &web] {
            store
                .create_project_item(&project.id, rule("Money", "Cents."))
                .await
                .unwrap();
        }
        let above = store.create_library_item(ws, rule("Money", "x")).await;
        assert!(why(above).contains("The project"));

        // A skill hides a command of the same name. Other kinds have files of their own.
        let command = |name: &str| ItemDraft {
            name: name.into(),
            used_by: None,
            body: ItemBody::Command {
                description: String::new(),
                argument_hint: String::new(),
                text: "Go.".into(),
            },
        };
        let skill = ItemDraft {
            name: "Ship".into(),
            used_by: None,
            body: ItemBody::Skill {
                description: "When you ship".into(),
                tags: vec![],
                text: "Go.".into(),
                files: vec![],
            },
        };
        store.create_library_item(ws, skill).await.unwrap();
        store
            .create_library_item(ws, command("Tests"))
            .await
            .unwrap();
        let hidden = store.create_library_item(ws, command("/ship")).await;
        assert!(why(hidden).contains("\"Ship\" (skill)"));
    }

    #[tokio::test]
    async fn an_item_for_a_deleted_project_does_not_reach_the_others() {
        let (store, _dir) = temp_store().await;
        let api = seed_project(&store).await;
        let web = second_project(&store, &api).await;
        let mut draft = rule("Persistence", "Migrations only.");
        draft.used_by = Some(vec![web.id.clone(), web.id.clone()]);
        let item = store
            .create_library_item(&api.workspace_id, draft.clone())
            .await
            .unwrap();
        assert_eq!(item.used_by.as_deref(), Some(&[web.id.clone()][..]));
        // Only who uses it changes, so it is the same version.
        draft.used_by = None;
        let everywhere = store.update_library_item(&item.id, 1, draft.clone()).await;
        let everywhere = everywhere.unwrap();
        assert_eq!((everywhere.used_by, everywhere.version), (None, 1));
        draft.used_by = Some(vec![web.id.clone()]);
        store
            .update_library_item(&item.id, 1, draft.clone())
            .await
            .unwrap();

        store.delete_project(&web.id).await.unwrap();
        let all = store.list_library(&api.workspace_id).await.unwrap();
        assert_eq!(all[0].used_by.as_deref(), Some(&[][..]));
        assert!(in_project(&all, &api.id).is_empty());

        // A project of another workspace, or none at all, changes nothing.
        let elsewhere = store.create_workspace("Other", "").await.unwrap();
        let other = project_in(&store, &elsewhere.id, "docs-site").await;
        for id in [other.id.clone(), "gone".into()] {
            draft.used_by = Some(vec![api.id.clone(), id]);
            let refused = store.update_library_item(&item.id, 1, draft.clone()).await;
            assert!(matches!(refused, Err(StoreError::NotFound { .. })));
        }
        let same = store.get_library_item(&item.id).await.unwrap();
        assert_eq!(same.used_by.as_deref(), Some(&[][..]));
        let body = item.body.clone();
        let across = store.override_library_item(&item.id, &other.id, body).await;
        assert!(why(across).contains("own workspace"));
    }

    #[tokio::test]
    async fn an_item_keeps_its_kind_and_can_be_switched_off() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let item = store
            .create_library_item(&project.workspace_id, rule("Tests", "Test first."))
            .await
            .unwrap();
        let template = ItemBody::Template { text: "x".into() };
        let mut draft = rule("Tests", "");
        draft.body = template.clone();
        let other = store.update_library_item(&item.id, 1, draft).await;
        assert!(why(other).contains("another kind"));
        let other = store
            .override_library_item(&item.id, &project.id, template)
            .await;
        assert!(why(other).contains("another kind"));
        let empty = store
            .update_library_item(&item.id, 1, rule("Tests", " "))
            .await;
        assert!(why(empty).contains("empty"));

        store
            .set_library_item_enabled(&item.id, false)
            .await
            .unwrap();
        let off = store.get_library_item(&item.id).await.unwrap();
        assert_eq!((off.enabled, off.version), (false, 1));
        let gone = store.set_library_item_enabled("gone", true).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }

    #[tokio::test]
    async fn the_order_is_kept_for_each_workspace() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let other = store.create_workspace("Other", "").await.unwrap().id;
        let mut order = store.instruction_order(&ws).await.unwrap();
        assert_eq!(order, default_order());
        order.swap(1, 2);
        store.set_instruction_order(&ws, &order).await.unwrap();
        assert_eq!(store.instruction_order(&ws).await.unwrap(), order);
        let theirs = store.instruction_order(&other).await.unwrap();
        assert_eq!(theirs, default_order());
        let short = store.set_instruction_order(&ws, &order[1..]).await;
        assert!(why(short).contains("every source once"));
        let gone = store.set_instruction_order("gone", &order).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }
}
