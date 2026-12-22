//! What the files of a project are for.

use lodestone_domain::purposes::FilePurpose;

use crate::{now_ms, Store, StoreResult};

impl Store {
    /// Every purpose that is kept for a project, the oldest first.
    pub async fn file_purposes(&self, project_id: &str) -> StoreResult<Vec<FilePurpose>> {
        let rows = sqlx::query_as!(
            FilePurpose,
            "SELECT path, content_id, purpose FROM file_purposes WHERE project_id = ?
             ORDER BY updated_at, rowid",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Keeps purposes, next to those of other contents of the same files.
    pub async fn keep_file_purposes(
        &self,
        project_id: &str,
        purposes: &[FilePurpose],
    ) -> StoreResult<()> {
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        for p in purposes {
            sqlx::query!(
                "INSERT INTO file_purposes (project_id, path, content_id, purpose, updated_at)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (project_id, path, content_id) DO UPDATE SET purpose = excluded.purpose,
                    updated_at = excluded.updated_at",
                project_id,
                p.path,
                p.content_id,
                p.purpose,
                now
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::purposes::FilePurpose;

    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;

    fn purpose(path: &str, content_id: &str) -> FilePurpose {
        FilePurpose {
            path: path.into(),
            content_id: content_id.into(),
            purpose: format!("Made from {content_id}."),
        }
    }

    #[tokio::test]
    async fn a_purpose_is_kept_for_each_content() {
        let (store, _dir) = temp_store().await;
        let id = seed_project(&store).await.id;
        let first = [purpose("b.rs", "1"), purpose("a.rs", "1")];
        store.keep_file_purposes(&id, &first).await.unwrap();
        let second = [purpose("b.rs", "2")];
        store.keep_file_purposes(&id, &second).await.unwrap();
        let kept = store.file_purposes(&id).await.unwrap();
        assert_eq!(
            kept,
            [
                purpose("b.rs", "1"),
                purpose("a.rs", "1"),
                purpose("b.rs", "2")
            ]
        );
        store.delete_project(&id).await.unwrap();
        assert!(store.file_purposes(&id).await.unwrap().is_empty());
    }
}
