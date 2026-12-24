//! Writes the plan of a sized request: its documents, then its roadmap.

use lodestone_domain::library::in_project;
use lodestone_domain::plan::DocumentsAnswer;
use lodestone_domain::{DocumentKind, ItemBody, LibraryItem, PlanDraft, Project};
use lodestone_runner::AgentRunner;
use lodestone_store::now_ms;

use crate::documents::{file_name, DocumentError, Documents, TEXTS};
use crate::run::{Planner, PlanningError, PlanningEvent};

/// The documents that were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The request it belongs to, as it is now.
    pub draft: PlanDraft,
    /// Files a person changed during the run. Theirs stayed; the new text is in the history.
    pub kept: Vec<&'static str>,
}

/// The tags that skills of the library wait for. A skill reaches a task only when the plan uses its tag.
fn tags_text(library: &[LibraryItem], project_id: &str) -> String {
    let mut text = String::new();
    for item in in_project(library, project_id) {
        if let ItemBody::Skill {
            tags, description, ..
        } = &item.body
        {
            if !tags.is_empty() {
                let about = description.split_whitespace().collect::<Vec<_>>().join(" ");
                text.push_str(&format!("- `{}`: {about}\n", tags.join("`, `")));
            }
        }
    }
    if text.is_empty() {
        return text;
    }
    format!(
        "\n\nThere is help for tasks with certain tags. Give a task such a tag when the help fits it:\n\n{text}"
    )
}

impl<R: AgentRunner> Planner<R> {
    /// Writes `RULES.md`, `PRD.md` and `ARCHITECTURE.md`. `on_event` as in [`Planner::size`].
    pub async fn write_documents(
        &self,
        project: &Project,
        draft: &PlanDraft,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<Written, PlanningError> {
        let documents = Documents::new(&self.store, project);
        documents.prepare()?;
        let mut seen = Vec::new();
        for kind in TEXTS {
            let open = documents.open(kind).await?;
            seen.push((kind, open.and_then(|d| d.content)));
        }
        let started = now_ms();
        let answers = answers_text(draft);
        let answer = self
            .documents(
                project,
                &draft.request,
                &answers,
                &documents_text(&seen)?,
                on_event,
            )
            .await?;

        let mut kept = Vec::new();
        for (kind, before) in &seen {
            let text = text_of(&answer, *kind);
            if !documents.replace(*kind, text, before.as_deref()).await? {
                kept.push(file_name(*kind)?);
            }
        }
        let draft = self.store.set_plan_documents_at(draft, started).await?;
        Ok(Written { draft, kept })
    }

    /// Writes `roadmap.json` from the documents as they are now. `on_event` as in [`Planner::size`].
    pub async fn write_roadmap(
        &self,
        project: &Project,
        draft: &PlanDraft,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<PlanDraft, PlanningError> {
        let documents = Documents::new(&self.store, project);
        documents.prepare()?;
        let texts = documents.texts_for(draft).await?;
        // A document that changes from now on is not in this roadmap.
        let started = now_ms();
        let answers = answers_text(draft);
        let library = self.store.list_library(&project.workspace_id).await?;
        let background = format!(
            "{answers}\n\n{}{}",
            documents_text(&texts)?,
            tags_text(&library, &project.id)
        );
        let roadmap = self
            .roadmap(project, &draft.request, draft.size, &background, on_event)
            .await?;

        let text = format!("{:#}\n", serde_json::json!(roadmap));
        documents.put_roadmap(&text).await?;
        Ok(self.store.set_plan_roadmap_at(draft, started).await?)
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
fn answers_text(draft: &PlanDraft) -> String {
    let questions = draft.questions.as_deref().unwrap_or_default();
    let notes = match draft.notes.as_str() {
        "" => String::new(),
        notes => format!("\n\nThe person also wrote, word for word:\n\n{notes}"),
    };
    if questions.is_empty() {
        return format!("Nothing was unclear.{notes}");
    }
    let lines: Vec<_> = questions
        .iter()
        .map(|q| {
            let by = if q.is_own() {
                "in the person's own words"
            } else if q.answer.is_some() {
                "chosen by the person"
            } else {
                "default, not chosen by the person"
            };
            format!("- {}\n  {} ({by})", q.asked.question, q.answer_or_default())
        })
        .collect();
    lines.join("\n") + &notes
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
