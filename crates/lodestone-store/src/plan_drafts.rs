//! The request each project is planning.

use lodestone_domain::plan::{Question, SizeAnswer};
use lodestone_domain::{AskedQuestion, JobSize, PlanDraft};

use sqlx::SqliteConnection;

use crate::rows::{from_json, parse, to_json};
use crate::{now_ms, Store, StoreError, StoreResult};

struct PlanDraftRow {
    project_id: String,
    request: String,
    answer: String,
    size: String,
    questions: Option<String>,
    notes: String,
    roadmap_own: bool,
    documents_at: Option<i64>,
    roadmap_at: Option<i64>,
    roadmap_size: Option<String>,
    approved_at: Option<i64>,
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
            questions: r
                .questions
                .map(|raw| from_json("plan_drafts.questions", &raw))
                .transpose()?,
            notes: r.notes,
            roadmap_own: r.roadmap_own,
            documents_at: r.documents_at,
            roadmap_at: r
                .roadmap_at
                .filter(|_| r.roadmap_size.as_ref() == Some(&r.size)),
            approved_at: r.approved_at,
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
            r#"SELECT project_id, request, answer, size, questions, notes, roadmap_own AS "roadmap_own: bool",
                documents_at, roadmap_at, roadmap_size, approved_at, created_at, updated_at
             FROM plan_drafts WHERE project_id = ?"#,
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
                size = excluded.size, questions = NULL, notes = '', documents_at = NULL,
                roadmap_at = NULL, approved_at = NULL, created_at = excluded.created_at, updated_at = excluded.updated_at",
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
        let done = sqlx::query!(
            "UPDATE plan_drafts SET size = ?, updated_at = ? WHERE project_id = ? AND approved_at IS NULL",
            size,
            now,
            project_id
        )
        .execute(&self.pool)
        .await?;
        self.changed_plan(project_id, done.rows_affected()).await
    }

    /// Keeps the questions about the request, none of them answered yet.
    pub async fn save_plan_questions(
        &self,
        project_id: &str,
        questions: &[Question],
    ) -> StoreResult<PlanDraft> {
        let asked: Vec<_> = questions
            .iter()
            .map(|q| AskedQuestion {
                asked: q.clone(),
                answer: None,
            })
            .collect();
        let mut tx = self.begin_write().await?;
        let changed = write_questions(&mut tx, project_id, &asked).await?;
        tx.commit().await?;
        self.changed_plan(project_id, changed).await
    }

    /// Keeps the user's answer to a question, counted from 0. It must be one of its options.
    pub async fn answer_plan_question(
        &self,
        project_id: &str,
        index: usize,
        answer: &str,
    ) -> StoreResult<PlanDraft> {
        self.change_answer(project_id, index, |question| {
            let is_option = question.asked.options.iter().any(|o| o == answer);
            question.answer = Some(answer.to_owned());
            is_option
        })
        .await
    }

    /// Keeps an answer in the user's own words. Without words, the question has no answer again.
    pub async fn answer_in_own_words(
        &self,
        project_id: &str,
        index: usize,
        words: &str,
    ) -> StoreResult<PlanDraft> {
        let words = own_words(words)?;
        self.change_answer(project_id, index, |question| {
            question.answer = (!words.is_empty()).then(|| words.to_owned());
            true
        })
        .await
    }

    /// Keeps what the user wrote besides the questions. A plan that was written without it no longer fits.
    pub async fn set_plan_notes(&self, project_id: &str, notes: &str) -> StoreResult<PlanDraft> {
        let notes = own_words(notes)?;
        if self.require_plan_draft(project_id).await?.notes == notes {
            return self.require_plan_draft(project_id).await;
        }
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE plan_drafts SET notes = ?, documents_at = NULL, roadmap_at = NULL, updated_at = ?
             WHERE project_id = ? AND approved_at IS NULL",
            notes,
            now,
            project_id
        )
        .execute(&self.pool)
        .await?;
        self.changed_plan(project_id, done.rows_affected()).await
    }

    /// Notes that the user changed the tasks of the plan by hand.
    pub async fn set_own_roadmap(&self, project_id: &str) -> StoreResult<PlanDraft> {
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE plan_drafts SET roadmap_own = 1, updated_at = ? WHERE project_id = ? AND approved_at IS NULL",
            now,
            project_id
        )
        .execute(&self.pool)
        .await?;
        self.changed_plan(project_id, done.rows_affected()).await
    }

    /// Changes a question, counted from 0. `change` says whether that is an answer.
    async fn change_answer(
        &self,
        project_id: &str,
        index: usize,
        change: impl FnOnce(&mut AskedQuestion) -> bool,
    ) -> StoreResult<PlanDraft> {
        // Read inside the transaction, so that two quick answers do not undo each other.
        let mut tx = self.begin_write().await?;
        let raw = sqlx::query_scalar!(
            "SELECT questions FROM plan_drafts WHERE project_id = ?",
            project_id
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| StoreError::not_found("plan", project_id))?;
        let mut questions: Vec<AskedQuestion> = raw
            .map(|raw| from_json("plan_drafts.questions", &raw))
            .transpose()?
            .unwrap_or_default();
        let question = questions.get_mut(index);
        if !question.is_some_and(change) {
            let why = "That answer is not one of the options.";
            return Err(StoreError::Invalid(why.into()));
        }
        let changed = write_questions(&mut tx, project_id, &questions).await?;
        tx.commit().await?;
        self.changed_plan(project_id, changed).await
    }

    /// Notes that the documents are written for `planned`, unless it changed since then. An earlier roadmap no longer fits.
    pub async fn set_plan_documents_at(
        &self,
        planned: &PlanDraft,
        at: i64,
    ) -> StoreResult<PlanDraft> {
        let questions = questions_json(planned.questions.as_deref())?;
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE plan_drafts SET documents_at = ?, roadmap_at = NULL, updated_at = ?
             WHERE project_id = ? AND approved_at IS NULL AND request = ? AND questions IS ?",
            at,
            now,
            planned.project_id,
            planned.request,
            questions
        )
        .execute(&self.pool)
        .await?;
        self.changed_plan(&planned.project_id, done.rows_affected())
            .await
    }

    /// Notes that the roadmap is written for `planned` at its size, unless its request or answers
    /// changed since then.
    pub async fn set_plan_roadmap_at(
        &self,
        planned: &PlanDraft,
        at: i64,
    ) -> StoreResult<PlanDraft> {
        let size = planned.size.as_str();
        let questions = questions_json(planned.questions.as_deref())?;
        let now = now_ms();
        let done = sqlx::query!(
            "UPDATE plan_drafts SET roadmap_at = ?, roadmap_size = ?, roadmap_own = 0, updated_at = ?
             WHERE project_id = ? AND approved_at IS NULL AND request = ? AND questions IS ?",
            at,
            size,
            now,
            planned.project_id,
            planned.request,
            questions
        )
        .execute(&self.pool)
        .await?;
        self.changed_plan(&planned.project_id, done.rows_affected())
            .await
    }

    /// The plan after a change. An approved one takes no changes: its tasks exist already.
    async fn changed_plan(&self, project_id: &str, rows: u64) -> StoreResult<PlanDraft> {
        let draft = self.require_plan_draft(project_id).await?;
        if rows > 0 {
            return Ok(draft);
        }
        let why = if draft.approved_at.is_some() {
            "This plan is approved and can no longer be changed."
        } else {
            "The request or its answers changed during the run. Write this part of the plan again."
        };
        Err(StoreError::Invalid(why.into()))
    }

    pub(crate) async fn require_plan_draft(&self, project_id: &str) -> StoreResult<PlanDraft> {
        self.get_plan_draft(project_id)
            .await?
            .ok_or_else(|| StoreError::not_found("plan", project_id))
    }
}

/// Most characters of an answer in own words, or of the notes.
const MAX_WORDS: usize = 4_000;

fn own_words(words: &str) -> StoreResult<&str> {
    let words = words.trim();
    if words.chars().count() > MAX_WORDS {
        let why = format!("Use at most {MAX_WORDS} characters.");
        return Err(StoreError::Invalid(why));
    }
    Ok(words)
}

fn questions_json(questions: Option<&[AskedQuestion]>) -> StoreResult<Option<String>> {
    questions
        .map(|q| to_json("plan_drafts.questions", q))
        .transpose()
}

/// Other questions or answers make the written plan an old one. Gives the number of changed plans.
async fn write_questions(
    conn: &mut SqliteConnection,
    project_id: &str,
    questions: &[AskedQuestion],
) -> StoreResult<u64> {
    let raw = to_json("plan_drafts.questions", questions)?;
    let now = now_ms();
    let done = sqlx::query!(
        "UPDATE plan_drafts SET questions = ?, documents_at = NULL, roadmap_at = NULL, updated_at = ?
         WHERE project_id = ? AND approved_at IS NULL",
        raw,
        now,
        project_id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use lodestone_domain::plan::{Question, SizeAnswer, SizeEstimates};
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
    async fn own_words_are_kept_and_make_the_written_plan_an_old_one() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let answer = SizeAnswer {
            size: JobSize::Large,
            reasons: vec!["Big.".into()],
            tags: vec![],
            token_estimates: SizeEstimates {
                small: 1,
                medium: 2,
                large: 3,
            },
        };
        store
            .save_plan_draft(&p.id, "Rates", &answer)
            .await
            .unwrap();
        let asked = Question {
            question: "When?".into(),
            options: vec!["Now".into(), "Later".into()],
            default_option: "Now".into(),
        };
        let draft = store.save_plan_questions(&p.id, &[asked]).await.unwrap();
        store.set_plan_documents_at(&draft, 5).await.unwrap();
        let draft = store
            .answer_in_own_words(&p.id, 0, " On Fridays ")
            .await
            .unwrap();
        let question = &draft.questions.as_ref().unwrap()[0];
        assert_eq!(question.answer_or_default(), "On Fridays");
        assert!(question.is_own() && draft.documents_at.is_none());
        store.set_plan_documents_at(&draft, 6).await.unwrap();
        let draft = store.set_plan_notes(&p.id, "Ask Mia.").await.unwrap();
        assert_eq!(
            (draft.notes.as_str(), draft.documents_at),
            ("Ask Mia.", None)
        );
        let draft = store.answer_in_own_words(&p.id, 0, "").await.unwrap();
        assert_eq!(draft.questions.unwrap()[0].answer, None);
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

    fn question(text: &str) -> Question {
        Question {
            question: text.into(),
            options: vec!["On issue".into(), "On payment".into()],
            default_option: "On issue".into(),
        }
    }

    #[tokio::test]
    async fn questions_are_kept_with_their_answers() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let draft = store
            .save_plan_draft(&p.id, "Many currencies", &sized(JobSize::Large))
            .await
            .unwrap();
        assert_eq!(draft.questions, None);
        assert!(matches!(
            store.answer_plan_question(&p.id, 0, "On issue").await,
            Err(StoreError::Invalid(_))
        ));

        let asked = [
            question("When is the rate fixed?"),
            question("And the tax?"),
        ];
        store.save_plan_questions(&p.id, &asked).await.unwrap();
        let draft = store
            .answer_plan_question(&p.id, 1, "On payment")
            .await
            .unwrap();
        let questions = draft.questions.unwrap();
        assert_eq!(questions[0].answer, None);
        assert_eq!(questions[1].answer.as_deref(), Some("On payment"));
        // What is not answered gets the default.
        let used: Vec<_> = questions.iter().map(|q| q.answer_or_default()).collect();
        assert_eq!(used, ["On issue", "On payment"]);

        for (index, answer) in [(1, "Never"), (2, "On issue")] {
            let refused = store.answer_plan_question(&p.id, index, answer).await;
            assert!(matches!(refused, Err(StoreError::Invalid(_))));
        }
    }

    #[tokio::test]
    async fn another_size_keeps_the_questions_and_another_request_does_not() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let large = sized(JobSize::Large);
        store
            .save_plan_draft(&p.id, "Many currencies", &large)
            .await
            .unwrap();
        // An empty list is an answer too: nothing is unclear.
        let draft = store.save_plan_questions(&p.id, &[]).await.unwrap();
        assert_eq!(draft.questions, Some(vec![]));
        let draft = store.set_plan_size(&p.id, JobSize::Small).await.unwrap();
        assert_eq!(draft.questions, Some(vec![]));

        let draft = store
            .save_plan_draft(&p.id, "Invoices as PDF", &large)
            .await
            .unwrap();
        assert_eq!(draft.questions, None);
    }

    #[tokio::test]
    async fn a_written_plan_is_old_once_an_answer_changes() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let large = sized(JobSize::Large);
        store
            .save_plan_draft(&p.id, "Many currencies", &large)
            .await
            .unwrap();
        store
            .save_plan_questions(&p.id, &[question("When is the rate fixed?")])
            .await
            .unwrap();
        let write = || async {
            let draft = store.get_plan_draft(&p.id).await.unwrap().unwrap();
            let draft = store.set_plan_documents_at(&draft, 10).await.unwrap();
            let draft = store.set_plan_roadmap_at(&draft, 20).await.unwrap();
            assert_eq!((draft.documents_at, draft.roadmap_at), (Some(10), Some(20)));
        };
        write().await;
        let draft = store.get_plan_draft(&p.id).await.unwrap().unwrap();
        let draft = store.set_plan_documents_at(&draft, 30).await.unwrap();
        assert_eq!((draft.documents_at, draft.roadmap_at), (Some(30), None));

        write().await;
        let draft = store
            .answer_plan_question(&p.id, 0, "On payment")
            .await
            .unwrap();
        assert_eq!((draft.documents_at, draft.roadmap_at), (None, None));
        write().await;
        let draft = store
            .save_plan_draft(&p.id, "Many currencies", &large)
            .await
            .unwrap();
        assert_eq!((draft.documents_at, draft.roadmap_at), (None, None));
    }

    #[tokio::test]
    async fn a_roadmap_counts_only_for_its_size() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let draft = store
            .save_plan_draft(&p.id, "Many currencies", &sized(JobSize::Medium))
            .await
            .unwrap();
        store.set_plan_roadmap_at(&draft, 20).await.unwrap();
        let draft = store.set_plan_size(&p.id, JobSize::Large).await.unwrap();
        assert_eq!(draft.roadmap_at, None);
        // The arrow keys pass by other sizes: going back must not cost a new run.
        let draft = store.set_plan_size(&p.id, JobSize::Medium).await.unwrap();
        assert_eq!(draft.roadmap_at, Some(20));
    }
}
