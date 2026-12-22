//! Document metadata and version history.
//!
//! The file on disk is the source of truth. Callers write the file
//! (atomically), then record the new version here.

use lodestone_domain::{Document, DocumentKind};
use serde::Serialize;
use serde_json::json;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// Input for registering a document.
#[derive(Debug, Clone)]
pub struct NewDocument {
    /// Owning project.
    pub project_id: String,
    /// Kind.
    pub kind: DocumentKind,
    /// Path relative to the project root.
    pub path: String,
}

/// One saved version of a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocumentVersion {
    /// Version number.
    pub version: i64,
    /// Full content at that version.
    pub content: String,
    /// When it was saved.
    pub created_at: i64,
}

struct DocumentRow {
    id: String,
    project_id: String,
    kind: String,
    path: String,
    version: i64,
    approved: bool,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<DocumentRow> for Document {
    type Error = StoreError;

    fn try_from(r: DocumentRow) -> StoreResult<Self> {
        Ok(Document {
            id: r.id,
            project_id: r.project_id,
            kind: parse(&r.kind)?,
            path: r.path,
            version: r.version,
            approved: r.approved,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

impl Store {
    /// Records a new version of a document, creating its row on first save. A new version clears
    /// approval. The text of the latest version again is not a new one.
    pub async fn save_document_version(
        &self,
        input: &NewDocument,
        content: &str,
    ) -> StoreResult<Document> {
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        let existing = sqlx::query!(
            "SELECT id, version FROM documents WHERE project_id = ? AND path = ?",
            input.project_id,
            input.path
        )
        .fetch_optional(&mut *tx)
        .await?;
        let (id, version) = match existing {
            Some(row) => {
                let latest = sqlx::query_scalar!(
                    "SELECT content FROM document_versions WHERE document_id = ? AND version = ?",
                    row.id,
                    row.version
                )
                .fetch_optional(&mut *tx)
                .await?;
                if latest.as_deref() == Some(content) {
                    drop(tx);
                    return self.get_document(&row.id).await;
                }
                let version = row.version + 1;
                sqlx::query!(
                    "UPDATE documents SET version = ?, approved = 0, updated_at = ? WHERE id = ?",
                    version,
                    now,
                    row.id
                )
                .execute(&mut *tx)
                .await?;
                (row.id, version)
            }
            None => {
                let id = new_id();
                let kind = input.kind.as_str();
                sqlx::query!(
                    "INSERT INTO documents (id, project_id, kind, path, version, approved, created_at, updated_at)
                     VALUES (?, ?, ?, ?, 1, 0, ?, ?)",
                    id,
                    input.project_id,
                    kind,
                    input.path,
                    now,
                    now
                )
                .execute(&mut *tx)
                .await?;
                (id, 1)
            }
        };
        let vid = new_id();
        sqlx::query!(
            "INSERT INTO document_versions (id, document_id, version, content, created_at)
             VALUES (?, ?, ?, ?, ?)",
            vid,
            id,
            version,
            content,
            now
        )
        .execute(&mut *tx)
        .await?;
        insert_event(
            &mut tx,
            &NewEvent::new(
                event_kinds::DOCUMENT_SAVED,
                Some(&input.project_id),
                None,
                json!({ "document_id": id, "path": input.path, "version": version }),
            ),
        )
        .await?;
        tx.commit().await?;
        self.get_document(&id).await
    }

    /// Loads one document's metadata.
    pub async fn get_document(&self, id: &str) -> StoreResult<Document> {
        let row = sqlx::query_as!(
            DocumentRow,
            r#"SELECT id, project_id, kind, path, version, approved AS "approved: bool", created_at, updated_at
               FROM documents WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| StoreError::not_found("document", id))?;
        row.try_into()
    }

    /// Documents of a project.
    pub async fn list_documents(&self, project_id: &str) -> StoreResult<Vec<Document>> {
        let rows = sqlx::query_as!(
            DocumentRow,
            r#"SELECT id, project_id, kind, path, version, approved AS "approved: bool", created_at, updated_at
               FROM documents WHERE project_id = ? ORDER BY kind, path"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(Document::try_from).collect()
    }

    /// Version history of a document, newest first.
    pub async fn list_document_versions(
        &self,
        document_id: &str,
    ) -> StoreResult<Vec<DocumentVersion>> {
        let rows = sqlx::query_as!(
            DocumentVersion,
            "SELECT version, content, created_at FROM document_versions
             WHERE document_id = ? ORDER BY version DESC",
            document_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Marks every document of a project approved (or not).
    pub async fn set_documents_approved(
        &self,
        project_id: &str,
        approved: bool,
    ) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE documents SET approved = ?, updated_at = ? WHERE project_id = ?",
            approved,
            now,
            project_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    #[tokio::test]
    async fn versions_increment_and_clear_approval() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let input = NewDocument {
            project_id: p.id.clone(),
            kind: DocumentKind::Prd,
            path: ".lodestone/docs/PRD.md".into(),
        };
        let d1 = store.save_document_version(&input, "v1").await.unwrap();
        assert_eq!(d1.version, 1);
        store.set_documents_approved(&p.id, true).await.unwrap();
        assert!(store.get_document(&d1.id).await.unwrap().approved);

        // The same text again changes nothing.
        let same = store.save_document_version(&input, "v1").await.unwrap();
        assert_eq!((same.version, same.approved), (1, true));

        let d2 = store.save_document_version(&input, "v2").await.unwrap();
        assert_eq!(
            (d2.id.as_str(), d2.version, d2.approved),
            (d1.id.as_str(), 2, false)
        );

        let versions = store.list_document_versions(&d1.id).await.unwrap();
        let contents: Vec<_> = versions.iter().map(|v| v.content.as_str()).collect();
        assert_eq!(contents, ["v2", "v1"]);
        assert_eq!(store.list_documents(&p.id).await.unwrap().len(), 1);
    }
}
