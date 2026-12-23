//! What Lodestone wrote into the projects from the library, and each time it did.

use std::collections::BTreeMap;

use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::{now_ms, Store, StoreResult};

/// One time that the library was applied to a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryApply {
    /// Its id, which also names the folder with the backup.
    pub id: String,
    /// The project.
    pub project_id: String,
    /// The files that changed, as JSON of `lodestone-library`.
    pub files: String,
    /// When it was.
    pub created_at: i64,
}

impl Store {
    /// What is Lodestone's in each file of a project, by path.
    pub async fn library_files(&self, project_id: &str) -> StoreResult<BTreeMap<String, String>> {
        let rows = sqlx::query!(
            "SELECT path, content FROM library_files WHERE project_id = ?",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.path, r.content)).collect())
    }

    /// Keeps what is Lodestone's in each file of a project now. What is not in `files` is forgotten.
    pub async fn set_library_files(
        &self,
        project_id: &str,
        files: &BTreeMap<String, String>,
    ) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!("DELETE FROM library_files WHERE project_id = ?", project_id)
            .execute(&mut *tx)
            .await?;
        for (path, content) in files {
            sqlx::query!(
                "INSERT INTO library_files (project_id, path, content) VALUES (?, ?, ?)",
                project_id,
                path,
                content
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Notes that the library is about to be applied. `count` is the number of files.
    pub async fn add_library_apply(&self, apply: &LibraryApply, count: usize) -> StoreResult<()> {
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "INSERT INTO library_applies (id, project_id, files, created_at) VALUES (?, ?, ?, ?)",
            apply.id,
            apply.project_id,
            apply.files,
            apply.created_at
        )
        .execute(&mut *tx)
        .await?;
        insert_event(&mut tx, &applied(&apply.project_id, "applied", count)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// The last time the library was applied to a project and not undone.
    pub async fn last_library_apply(&self, project_id: &str) -> StoreResult<Option<LibraryApply>> {
        Ok(sqlx::query_as!(
            LibraryApply,
            "SELECT id, project_id, files, created_at FROM library_applies
             WHERE project_id = ? AND undone_at IS NULL ORDER BY created_at DESC, id DESC LIMIT 1",
            project_id
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Notes that an apply was undone. `count` is the number of files that are back.
    pub async fn undo_library_apply(&self, apply: &LibraryApply, count: usize) -> StoreResult<()> {
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        sqlx::query!(
            "UPDATE library_applies SET undone_at = ? WHERE id = ?",
            now,
            apply.id
        )
        .execute(&mut *tx)
        .await?;
        insert_event(&mut tx, &applied(&apply.project_id, "undone", count)).await?;
        tx.commit().await?;
        Ok(())
    }
}

fn applied(project_id: &str, action: &str, count: usize) -> NewEvent {
    NewEvent::new(
        event_kinds::LIBRARY_APPLIED,
        Some(project_id),
        None,
        json!({ "action": action, "files": count }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn files_and_applies_are_kept_per_project() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let id = project.id.as_str();
        let files = |list: &[(&str, &str)]| -> BTreeMap<String, String> {
            let owned = list.iter().map(|(p, c)| ((*p).into(), (*c).into()));
            owned.collect()
        };
        let first = files(&[("CLAUDE.md", "a"), (".mcp.json", "b")]);
        store.set_library_files(id, &first).await.unwrap();
        let second = files(&[("CLAUDE.md", "c")]);
        store.set_library_files(id, &second).await.unwrap();
        assert_eq!(store.library_files(id).await.unwrap(), second);

        let apply = |name: &str, created_at| LibraryApply {
            id: name.into(),
            project_id: id.into(),
            files: "[]".into(),
            created_at,
        };
        assert_eq!(store.last_library_apply(id).await.unwrap(), None);
        for (name, at) in [("one", 1), ("two", 2)] {
            store.add_library_apply(&apply(name, at), 3).await.unwrap();
        }
        let last = store.last_library_apply(id).await.unwrap().unwrap();
        assert_eq!(last, apply("two", 2));
        store.undo_library_apply(&last, 3).await.unwrap();
        let last = store.last_library_apply(id).await.unwrap().unwrap();
        assert_eq!(last.id, "one");

        store.delete_project(id).await.unwrap();
        assert!(store.library_files(id).await.unwrap().is_empty());
        assert_eq!(store.last_library_apply(id).await.unwrap(), None);
    }
}
