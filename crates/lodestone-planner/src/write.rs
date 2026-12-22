//! Writes the plan of a sized request: its documents, then its roadmap.

use lodestone_domain::plan::DocumentsAnswer;
use lodestone_domain::{AskedQuestion, DocumentKind, PlanDraft, Project, Run};
use lodestone_runner::{AgentRunner, Canceller};
use lodestone_store::now_ms;

use crate::documents::{file_name, DocumentError, Documents, TEXTS};
use crate::run::{Planner, PlanningError};

/// A part of the plan that was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The request it belongs to, as it is now.
    pub draft: PlanDraft,
    /// Files a person changed during the run. Theirs stayed; the new text is in the history.
    pub kept: Vec<&'static str>,
}

impl<R: AgentRunner> Planner<R> {
    /// Writes `RULES.md`, `PRD.md` and `ARCHITECTURE.md`. `on_start` as in [`Planner::size`].
    pub async fn write_documents(
        &self,
        project: &Project,
        draft: &PlanDraft,
        on_start: impl FnMut(&Run, Canceller) + Send,
    ) -> Result<Written, PlanningError> {
        let seen = self.read_texts(project).await?;
        let started = now_ms();
        let answers = answers_text(draft.questions.as_deref().unwrap_or_default());
        let answer = self
            .documents(
                project,
                &draft.request,
                &answers,
                &documents_text(&seen)?,
                on_start,
            )
            .await?;

        let documents = Documents::new(&self.store, project);
        let mut kept = Vec::new();
        for (kind, before) in &seen {
            let text = text_of(&answer, *kind);
            if !documents.replace(*kind, text, before.as_deref()).await? {
                kept.push(file_name(*kind)?);
            }
        }
        let draft = self
            .store
            .set_plan_documents_at(&project.id, started)
            .await?;
        Ok(Written { draft, kept })
    }

    /// Writes `roadmap.json` from the documents as they are now. `on_start` as in [`Planner::size`].
    pub async fn write_roadmap(
        &self,
        project: &Project,
        draft: &PlanDraft,
        on_start: impl FnMut(&Run, Canceller) + Send,
    ) -> Result<Written, PlanningError> {
        let documents = Documents::new(&self.store, project);
        let before = documents.open(DocumentKind::Roadmap).await?;
        let before = before.and_then(|d| d.content);
        let texts = self.read_texts(project).await?;
        // A document that changes from now on is not in this roadmap.
        let started = now_ms();
        let answers = answers_text(draft.questions.as_deref().unwrap_or_default());
        let background = format!("{answers}\n\n{}", documents_text(&texts)?);
        let roadmap = self
            .roadmap(project, &draft.request, draft.size, &background, on_start)
            .await?;

        let kind = DocumentKind::Roadmap;
        let text = format!("{:#}\n", serde_json::json!(roadmap));
        let written = documents.replace(kind, &text, before.as_deref()).await?;
        let draft = self
            .store
            .set_plan_roadmap_at(&project.id, started, draft.size)
            .await?;
        let kept = if written {
            vec![]
        } else {
            vec![file_name(kind)?]
        };
        Ok(Written { draft, kept })
    }

    async fn read_texts(
        &self,
        project: &Project,
    ) -> Result<Vec<(DocumentKind, Option<String>)>, DocumentError> {
        let documents = Documents::new(&self.store, project);
        let mut texts = Vec::new();
        for kind in TEXTS {
            let open = documents.open(kind).await?;
            texts.push((kind, open.and_then(|d| d.content)));
        }
        Ok(texts)
    }
}

fn text_of(answer: &DocumentsAnswer, kind: DocumentKind) -> &str {
    match kind {
        DocumentKind::Rules => &answer.rules,
        DocumentKind::Prd => &answer.prd,
        _ => &answer.architecture,
    }
}

/// The questions with their answers, and who decided each.
fn answers_text(questions: &[AskedQuestion]) -> String {
    if questions.is_empty() {
        return "Nothing was unclear.".into();
    }
    let lines: Vec<_> = questions
        .iter()
        .map(|q| {
            let by = if q.answer.is_some() {
                "chosen by the person"
            } else {
                "default, not chosen by the person"
            };
            format!("- {}\n  {} ({by})", q.asked.question, q.answer_or_default())
        })
        .collect();
    lines.join("\n")
}

fn documents_text(texts: &[(DocumentKind, Option<String>)]) -> Result<String, DocumentError> {
    let mut parts = Vec::new();
    for (kind, text) in texts {
        if let Some(text) = text {
            let name = file_name(*kind)?;
            parts.push(format!(
                "<document name=\"{name}\">\n{}\n</document>",
                text.trim_end()
            ));
        }
    }
    if parts.is_empty() {
        return Ok("There are no documents yet.".into());
    }
    Ok(parts.join("\n"))
}
