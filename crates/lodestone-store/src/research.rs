//! What research tasks found out, and the documents that were made of it.

use lodestone_domain::{Document, DocumentKind, ResearchNote};

use crate::{Store, StoreResult};

impl Store {
    /// Keeps what a research task found out, in the place of what it found before.
    pub async fn keep_research_note(&self, note: &ResearchNote) -> StoreResult<()> {
        sqlx::query!(
            "INSERT INTO research_notes (task_id, run_id, text, summary, looked_at, waits, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (task_id) DO UPDATE SET run_id = excluded.run_id, text = excluded.text,
                summary = excluded.summary, looked_at = excluded.looked_at,
                waits = excluded.waits, created_at = excluded.created_at",
            note.task_id,
            note.run_id,
            note.text,
            note.summary,
            note.looked_at,
            note.waits,
            note.created_at
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// What a research task found out last, whether it was accepted or not.
    pub async fn research_note(&self, task_id: &str) -> StoreResult<Option<ResearchNote>> {
        let note = sqlx::query_as!(
            ResearchNote,
            r#"SELECT task_id, run_id, text, summary, looked_at, waits AS "waits: bool", created_at
               FROM research_notes WHERE task_id = ?"#,
            task_id
        );
        Ok(note.fetch_optional(&self.pool).await?)
    }

    /// Notes that what a task found out has to be found out anew: it was refused, or the user said something.
    pub async fn research_note_is_over(&self, task_id: &str) -> StoreResult<()> {
        sqlx::query!(
            "UPDATE research_notes SET waits = 0 WHERE task_id = ?",
            task_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Notes that a document is the result of a task.
    pub async fn link_research(&self, document_id: &str, task_id: &str) -> StoreResult<()> {
        sqlx::query!(
            "INSERT INTO research_documents (document_id, task_id) VALUES (?, ?)
             ON CONFLICT (document_id) DO UPDATE SET task_id = excluded.task_id",
            document_id,
            task_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The documents of research of a project, the oldest first, each with the task it comes from when that is still there.
    pub async fn research_documents(
        &self,
        project_id: &str,
    ) -> StoreResult<Vec<(Document, Option<String>)>> {
        let mut documents = self.list_documents(project_id).await?;
        documents.retain(|d| d.kind == DocumentKind::Research);
        documents.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        let rows = sqlx::query!(
            "SELECT r.document_id, r.task_id FROM research_documents r
             JOIN documents d ON d.id = r.document_id WHERE d.project_id = ?",
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        let of = |id: &str| rows.iter().find(|r| r.document_id == id)?.task_id.clone();
        Ok(documents
            .into_iter()
            .map(|d| {
                let task = of(&d.id);
                (d, task)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::{DocumentKind, ResearchNote, RunKind};

    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::{NewDocument, NewRun, NewTask};

    #[tokio::test]
    async fn the_last_note_counts_and_a_document_outlives_its_task() {
        let (store, _dir) = temp_store().await;
        let project = seed_project(&store).await;
        let task = NewTask {
            project_id: project.id.clone(),
            title: "Compare rate services".into(),
            ..Default::default()
        };
        let task = store.create_task(&task).await.unwrap();
        let run = NewRun {
            project_id: project.id.clone(),
            task_id: Some(task.id.clone()),
            kind: RunKind::Research,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = store.create_run(&run).await.unwrap();
        assert_eq!(store.research_note(&task.id).await.unwrap(), None);
        let mut note = ResearchNote {
            task_id: task.id.clone(),
            run_id: run.id,
            text: "one".into(),
            summary: "s".into(),
            looked_at: String::new(),
            waits: true,
            created_at: 1,
        };
        store.keep_research_note(&note).await.unwrap();
        note.text = "two".into();
        store.keep_research_note(&note).await.unwrap();
        assert_eq!(
            store.research_note(&task.id).await.unwrap(),
            Some(note.clone())
        );
        store.research_note_is_over(&task.id).await.unwrap();
        let over = store.research_note(&task.id).await.unwrap().unwrap();
        assert!(!over.waits && over.text == "two");

        let new = NewDocument {
            project_id: project.id.clone(),
            kind: DocumentKind::Research,
            path: ".lodestone/docs/research/a.md".into(),
        };
        let document = store.save_document_version(&new, "two").await.unwrap();
        store.link_research(&document.id, &task.id).await.unwrap();
        let all = store.research_documents(&project.id).await.unwrap();
        assert_eq!(all, [(document.clone(), Some(task.id.clone()))]);
        sqlx::query("DELETE FROM tasks")
            .execute(store.pool())
            .await
            .unwrap();
        let all = store.research_documents(&project.id).await.unwrap();
        assert_eq!(all, [(document, None)]);
    }
}
