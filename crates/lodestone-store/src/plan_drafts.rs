//! The request each project is planning.

use lodestone_domain::plan::SizeAnswer;
use lodestone_domain::{JobSize, PlanDraft};

use crate::rows::{from_json, parse, to_json};
use crate::{now_ms, Store, StoreError, StoreResult};

struct PlanDraftRow {
    project_id: String,
    request: String,
    answer: String,
    size: String,
    created_at: i64,
    updated_at: i64,
}

impl TryFrom<PlanDraftRow> for PlanDraft {
    type Error = StoreError;

    fn try_from(r: PlanDraftRow) -> StoreResult<Self> {
        Ok(PlanDraft {
            project_id: r.project_id,
            request: r.request,
            answer: from_json("plan_drafts.answer", &r.answer)?,
            size: parse(&r.size)?,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
    }
}

impl Store {
    /// The request a project is planning, if there is one.
    pub async fn get_plan_draft(&self, project_id: &str) -> StoreResult<Option<PlanDraft>> {
        sqlx::query_as!(
            PlanDraftRow,
            "SELECT project_id, request, answer, size, created_at, updated_at
             FROM plan_drafts WHERE project_id = ?",
            project_id
        )
        .fetch_optional(&self.pool)
        .await?
        .map(PlanDraft::try_from)
        .transpose()
    }

    /// Keeps a sized request, in place of the project's last one.
    pub async fn save_plan_draft(
        &self,
        project_id: &str,
        request: &str,
        answer: &SizeAnswer,
    ) -> StoreResult<PlanDraft> {
        let raw = to_json("plan_drafts.answer", answer)?;
        let size = answer.size.as_str();
        let now = now_ms();
        sqlx::query!(
            "INSERT INTO plan_drafts (project_id, request, answer, size, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (project_id) DO UPDATE SET request = excluded.request, answer = excluded.answer,
                size = excluded.size, created_at = excluded.created_at, updated_at = excluded.updated_at",
            project_id,
            request,
            raw,
            size,
            now,
            now
        )
        .execute(&self.pool)
        .await?;
        self.require_plan_draft(project_id).await
    }

    /// Changes the size to plan for. What Claude Code answered stays as it was.
    pub async fn set_plan_size(&self, project_id: &str, size: JobSize) -> StoreResult<PlanDraft> {
        let size = size.as_str();
        let now = now_ms();
        sqlx::query!(
            "UPDATE plan_drafts SET size = ?, updated_at = ? WHERE project_id = ?",
            size,
            now,
            project_id
        )
        .execute(&self.pool)
        .await?;
        self.require_plan_draft(project_id).await
    }

    async fn require_plan_draft(&self, project_id: &str) -> StoreResult<PlanDraft> {
        self.get_plan_draft(project_id)
            .await?
            .ok_or_else(|| StoreError::not_found("plan", project_id))
    }
}

#[cfg(test)]
mod tests {
    use lodestone_domain::plan::{SizeAnswer, SizeEstimates};
    use lodestone_domain::JobSize;

    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use crate::StoreError;

    fn sized(size: JobSize) -> SizeAnswer {
        SizeAnswer {
            size,
            reasons: vec!["One button.".into()],
            tags: vec!["ui".into()],
            token_estimates: SizeEstimates {
                small: 40_000,
                medium: 90_000,
                large: 300_000,
            },
        }
    }

    #[tokio::test]
    async fn a_project_has_one_draft_and_a_new_request_replaces_it() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        assert_eq!(store.get_plan_draft(&p.id).await.unwrap(), None);

        let first = sized(JobSize::Small);
        let draft = store
            .save_plan_draft(&p.id, "Add a dark theme", &first)
            .await
            .unwrap();
        assert_eq!((draft.size, &draft.answer), (JobSize::Small, &first));
        assert_eq!(store.get_plan_draft(&p.id).await.unwrap(), Some(draft));

        store.set_plan_size(&p.id, JobSize::Large).await.unwrap();
        let second = sized(JobSize::Medium);
        store
            .save_plan_draft(&p.id, "Invoices as PDF", &second)
            .await
            .unwrap();
        let draft = store.get_plan_draft(&p.id).await.unwrap().unwrap();
        assert_eq!(draft.request, "Invoices as PDF");
        // The choice made for the old request does not carry over.
        assert_eq!((draft.size, draft.answer), (JobSize::Medium, second));
    }

    #[tokio::test]
    async fn the_users_size_does_not_change_the_answer() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let missing = store.set_plan_size(&p.id, JobSize::Large).await;
        assert!(matches!(missing, Err(StoreError::NotFound { .. })));

        store
            .save_plan_draft(&p.id, "Add a dark theme", &sized(JobSize::Small))
            .await
            .unwrap();
        let draft = store.set_plan_size(&p.id, JobSize::Large).await.unwrap();
        assert_eq!(
            (draft.size, draft.answer.size),
            (JobSize::Large, JobSize::Small)
        );
    }

    #[tokio::test]
    async fn a_draft_goes_with_its_project() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        store
            .save_plan_draft(&p.id, "Add a dark theme", &sized(JobSize::Small))
            .await
            .unwrap();
        store.delete_project(&p.id).await.unwrap();
        assert_eq!(store.get_plan_draft(&p.id).await.unwrap(), None);
    }
}
