//! Where items of the library came from, and what the source said when they were taken over.

use lodestone_domain::{ItemBody, LibrarySource, SourceKind};

use crate::library::{delete, insert, read_item, update, Place};
use crate::rows::{from_json, parse, to_json};
use crate::{new_id, now_ms, valid_name, ItemDraft, Store, StoreError, StoreResult};

/// A place to take items from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDraft {
    /// What kind of place it is.
    pub kind: SourceKind,
    /// The folder or the git address. Empty for what comes with Lodestone.
    pub address: String,
    /// Its name.
    pub name: String,
    /// The commit it was read from.
    pub revision: Option<String>,
}

/// One item that the user takes over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenItem {
    /// Its name in the source.
    pub name: String,
    /// What the source says.
    pub body: ItemBody,
    /// The item that gets this body, and the version of it that the user saw. It keeps its own name.
    /// `None` for a new item.
    pub replaces: Option<(String, i64)>,
}

/// An item as its source had it when it was taken over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemOrigin {
    /// The item.
    pub item_id: String,
    /// Its name in the source.
    pub name: String,
    /// What the source said.
    pub body: ItemBody,
}

struct SourceRow {
    id: String,
    workspace_id: String,
    kind: String,
    address: String,
    name: String,
    revision: Option<String>,
    created_at: i64,
    updated_at: i64,
}

impl SourceRow {
    fn into_source(self) -> StoreResult<LibrarySource> {
        Ok(LibrarySource {
            kind: parse(&self.kind)?,
            id: self.id,
            workspace_id: self.workspace_id,
            address: self.address,
            name: self.name,
            revision: self.revision,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

impl Store {
    /// Where the items of a workspace came from, by name.
    pub async fn library_sources(&self, workspace_id: &str) -> StoreResult<Vec<LibrarySource>> {
        let rows = sqlx::query_as!(
            SourceRow,
            "SELECT id, workspace_id, kind, address, name, revision, created_at, updated_at
             FROM library_sources WHERE workspace_id = ? ORDER BY name COLLATE NOCASE, id",
            workspace_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(SourceRow::into_source).collect()
    }

    /// What was taken from a source, by the kind of place and its address. Nothing for a new one.
    pub async fn library_origins(
        &self,
        workspace_id: &str,
        kind: SourceKind,
        address: &str,
    ) -> StoreResult<Vec<ItemOrigin>> {
        let kind = kind.as_str();
        let rows = sqlx::query!(
            "SELECT o.item_id, o.name, o.body FROM library_origins o
             JOIN library_sources s ON s.id = o.source_id
             WHERE s.workspace_id = ? AND s.kind = ? AND s.address = ? ORDER BY o.item_id",
            workspace_id,
            kind,
            address
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(ItemOrigin {
                    item_id: r.item_id,
                    name: r.name,
                    body: from_json("library_origins.body", &r.body)?,
                })
            })
            .collect()
    }

    /// Takes items from a source into the library of a workspace: all of them, or none when one is
    /// refused. What an item said before stays among its versions.
    pub async fn take_library_items(
        &self,
        workspace_id: &str,
        source: &SourceDraft,
        items: Vec<TakenItem>,
    ) -> StoreResult<()> {
        self.get_workspace(workspace_id).await?;
        let name = valid_name("Source", &source.name)?;
        let (new, now, kind) = (new_id(), now_ms(), source.kind.as_str());
        let mut tx = self.begin_write().await?;
        let source_id = sqlx::query_scalar!(
            "INSERT INTO library_sources (id, workspace_id, kind, address, name, revision,
                created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (workspace_id, kind, address)
             DO UPDATE SET name = excluded.name, revision = excluded.revision,
                updated_at = excluded.updated_at
             RETURNING id",
            new,
            workspace_id,
            kind,
            source.address,
            name,
            source.revision,
            now,
            now
        )
        .fetch_one(&mut *tx)
        .await?;
        for item in items {
            let body = item.body.checked().map_err(StoreError::Invalid)?;
            let raw = to_json("library_origins.body", &body)?;
            // What the user wrote before, and must not lose when the source is removed.
            let mut before = None;
            let id = match item.replaces {
                Some((id, version)) => {
                    let old = read_item(&mut tx, &id).await?;
                    if old.workspace_id != workspace_id || old.project_id.is_some() {
                        let why = "Only an item of the workspace can get a version from a source.";
                        return Err(StoreError::Invalid(why.into()));
                    }
                    let origin = sqlx::query!(
                        "SELECT source_id, body, before_version FROM library_origins WHERE item_id = ?",
                        id
                    )
                    .fetch_optional(&mut *tx)
                    .await?;
                    before = match origin {
                        Some(o)
                            if o.source_id == source_id
                                && o.body == to_json("library_origins.body", &old.body)? =>
                        {
                            o.before_version
                        }
                        _ => Some(old.version),
                    };
                    let draft = ItemDraft {
                        name: old.name,
                        used_by: old.used_by,
                        body,
                    };
                    update(&mut tx, &id, version, draft).await?;
                    id
                }
                None => {
                    let place = Place {
                        workspace_id,
                        project_id: None,
                        overrides_id: None,
                    };
                    let draft = ItemDraft {
                        name: item.name.clone(),
                        used_by: None,
                        body,
                    };
                    insert(&mut tx, &place, draft).await?
                }
            };
            sqlx::query!(
                "INSERT INTO library_origins (item_id, source_id, name, body, before_version)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (item_id) DO UPDATE SET source_id = excluded.source_id,
                    name = excluded.name, body = excluded.body,
                    before_version = excluded.before_version",
                id,
                source_id,
                item.name,
                raw,
                before
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Forgets a source, and deletes its items. Those that somebody changed or renamed since stay in
    /// the library, and an item that was there before the source says again what it said then.
    /// Gives the names of what stays.
    pub async fn remove_library_source(&self, id: &str) -> StoreResult<Vec<String>> {
        let mut tx = self.begin_write().await?;
        let origins = sqlx::query!(
            "SELECT item_id, name, body, before_version FROM library_origins WHERE source_id = ?
             ORDER BY item_id",
            id
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut left = Vec::new();
        for origin in origins {
            let item = read_item(&mut tx, &origin.item_id).await?;
            let body: ItemBody = from_json("library_origins.body", &origin.body)?;
            match origin.before_version {
                Some(version) if item.body == body => {
                    let old = sqlx::query_scalar!(
                        "SELECT body FROM library_item_versions WHERE item_id = ? AND version = ?",
                        item.id,
                        version
                    )
                    .fetch_one(&mut *tx)
                    .await?;
                    let draft = ItemDraft {
                        name: item.name.clone(),
                        used_by: item.used_by,
                        body: from_json("library_item_versions.body", &old)?,
                    };
                    update(&mut tx, &item.id, item.version, draft).await?;
                }
                None if item.body == body && item.name == origin.name => {
                    delete(&mut tx, &item.id).await?;
                    continue;
                }
                _ => {}
            }
            left.push(item.name);
        }
        let done = sqlx::query!("DELETE FROM library_sources WHERE id = ?", id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::not_found("source", id));
        }
        tx.commit().await?;
        Ok(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_store;

    fn rule(text: &str) -> ItemBody {
        ItemBody::Rule {
            paths: vec![],
            priority: 50,
            text: text.into(),
        }
    }

    fn taken(name: &str, text: &str, replaces: Option<(&str, i64)>) -> TakenItem {
        TakenItem {
            name: name.into(),
            body: rule(text),
            replaces: replaces.map(|(id, version)| (id.to_owned(), version)),
        }
    }

    fn source(revision: &str) -> SourceDraft {
        SourceDraft {
            kind: SourceKind::Git,
            address: "https://git.acme.test/pack.git".into(),
            name: "pack".into(),
            revision: Some(revision.into()),
        }
    }

    #[tokio::test]
    async fn items_come_from_a_source_and_go_with_it() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let first = vec![taken("Style", "One.", None), taken("Tests", "Two.", None)];
        store
            .take_library_items(&ws, &source("a"), first)
            .await
            .unwrap();
        let items = store.list_library(&ws).await.unwrap();
        let sources = store.library_sources(&ws).await.unwrap();
        assert_eq!(sources.len(), 1);
        assert!(items
            .iter()
            .all(|i| i.source_id.as_ref() == Some(&sources[0].id)));

        // An update gives the item a new version. Its name and who uses it stay the user's.
        let draft = ItemDraft {
            name: "Our style".into(),
            used_by: Some(vec![]),
            body: rule("One."),
        };
        let own = store
            .update_library_item(&items[0].id, 1, draft)
            .await
            .unwrap();
        let next = vec![taken(
            "Style",
            "One and a half.",
            Some((&own.id, own.version)),
        )];
        store
            .take_library_items(&ws, &source("b"), next)
            .await
            .unwrap();
        let item = store.get_library_item(&own.id).await.unwrap();
        assert_eq!((item.name.as_str(), item.version), ("Our style", 3));
        assert_eq!(item.used_by.as_deref(), Some(&[][..]));
        let sources = store.library_sources(&ws).await.unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].revision.as_deref(), Some("b"));
        let origins = store
            .library_origins(&ws, SourceKind::Git, &source("").address)
            .await
            .unwrap();
        let origin = origins.iter().find(|o| o.item_id == own.id).unwrap();
        assert_eq!(
            (origin.name.as_str(), &origin.body),
            ("Style", &rule("One and a half."))
        );

        // What somebody changed is theirs.
        let draft = ItemDraft {
            name: "Tests".into(),
            used_by: None,
            body: rule("Mine."),
        };
        store
            .update_library_item(&items[1].id, 1, draft)
            .await
            .unwrap();
        let more = vec![taken("Money", "Cents.", None)];
        store
            .take_library_items(&ws, &source("b"), more)
            .await
            .unwrap();
        let mut left = store.remove_library_source(&sources[0].id).await.unwrap();
        left.sort();
        assert_eq!(left, ["Our style", "Tests"]);
        let items = store.list_library(&ws).await.unwrap();
        assert!(items.len() == 2 && items.iter().all(|i| i.source_id.is_none()));
        let gone = store.remove_library_source(&sources[0].id).await;
        assert!(matches!(gone, Err(StoreError::NotFound { .. })));
    }

    #[tokio::test]
    async fn what_was_there_before_a_source_comes_back() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let mine = |text: &str| ItemDraft {
            name: "Style".into(),
            used_by: None,
            body: rule(text),
        };
        let item = store.create_library_item(&ws, mine("Mine.")).await.unwrap();
        // Taken twice. What comes back is the text of the user, and not the first one of the source.
        for (version, text) in [(1, "Theirs."), (2, "Theirs, new.")] {
            let next = vec![taken("Style", text, Some((&item.id, version)))];
            store
                .take_library_items(&ws, &source("a"), next)
                .await
                .unwrap();
        }
        let id = store.library_sources(&ws).await.unwrap().remove(0).id;
        assert_eq!(store.remove_library_source(&id).await.unwrap(), ["Style"]);
        let now = store.get_library_item(&item.id).await.unwrap();
        assert_eq!((now.body, now.version), (rule("Mine."), 4));

        // What the user made of an item of the source comes back too.
        let first = vec![taken("Tests", "Theirs.", None)];
        store
            .take_library_items(&ws, &source("a"), first)
            .await
            .unwrap();
        let all = store.list_library(&ws).await.unwrap();
        let tests = all.iter().find(|i| i.name == "Tests").unwrap();
        let draft = ItemDraft {
            name: "Tests".into(),
            ..mine("Better.")
        };
        store
            .update_library_item(&tests.id, 1, draft)
            .await
            .unwrap();
        let next = vec![taken("Tests", "Theirs, new.", Some((&tests.id, 2)))];
        store
            .take_library_items(&ws, &source("a"), next)
            .await
            .unwrap();
        let id = store.library_sources(&ws).await.unwrap().remove(0).id;
        store.remove_library_source(&id).await.unwrap();
        let now = store.get_library_item(&tests.id).await.unwrap();
        assert_eq!(now.body, rule("Better."));
    }

    #[tokio::test]
    async fn when_one_item_is_refused_nothing_is_taken() {
        let (store, _dir) = temp_store().await;
        let ws = store.create_workspace("Acme", "").await.unwrap().id;
        let other = store.create_workspace("Other", "").await.unwrap().id;
        let draft = ItemDraft {
            name: "Tests".into(),
            used_by: None,
            body: rule("Mine."),
        };
        let mine = store.create_library_item(&ws, draft.clone()).await.unwrap();
        let theirs = store.create_library_item(&other, draft).await.unwrap();
        for bad in [
            taken("Tests", "x", None),
            taken("Tests", "x", Some((&mine.id, 7))),
            taken("Tests", "x", Some((&theirs.id, 1))),
            taken("Empty", " ", None),
        ] {
            let items = vec![taken("Style", "One.", None), bad.clone()];
            let refused = store.take_library_items(&ws, &source("a"), items).await;
            assert!(matches!(refused, Err(StoreError::Invalid(_))), "{bad:?}");
            assert_eq!(store.list_library(&ws).await.unwrap().len(), 1);
            assert!(store.library_sources(&ws).await.unwrap().is_empty());
        }
    }
}
