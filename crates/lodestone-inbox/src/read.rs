//! Lets Claude Code read what was dropped, and keeps what can be used of its answer.

use std::path::PathBuf;

use lodestone_context::secrets::mask;
use lodestone_domain::inbox::{check_proposals, Checked, KnownHere};
use lodestone_domain::{Addition, InboxDrop, InboxState, ProposalDraft, RunExitStatus};
use lodestone_library::find_secret;
use lodestone_planner::answer::Rejected;
use lodestone_planner::run::{Planner, PlanningError, PlanningEvent};
use lodestone_runner::AgentRunner;
use lodestone_store::{Store, StoreError};

use crate::known::{attachments, library_text, material_text, names_of, projects_text};

/// What stands in the place of a secret that was taken out of the material.
const HIDDEN: &str = "[hidden]";

/// Why something in the Inbox could not be worked on. The texts are for people.
#[derive(Debug, thiserror::Error)]
pub enum InboxError {
    /// It was read before, and its proposals are there.
    #[error("This was read already.")]
    ReadAlready,
    /// Claude Code answered twice, and nothing of it can be used.
    #[error("Nothing that Claude Code proposed can be used:\n- {}", .0.join("\n- "))]
    Unusable(Vec<String>),
    /// The run gave no answer.
    #[error(transparent)]
    Run(PlanningError),
    /// The database said no.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<PlanningError> for InboxError {
    fn from(error: PlanningError) -> Self {
        match error {
            PlanningError::Rejected(rejected) => Self::Unusable(rejected.reasons),
            other => Self::Run(other),
        }
    }
}

/// The Inbox of every workspace.
#[derive(Debug, Clone)]
pub struct Inbox<R> {
    planner: Planner<R>,
    store: Store,
}

impl<R: AgentRunner> Inbox<R> {
    /// `data_dir` is the app's data folder: it holds the run logs, and the user's own prompts.
    pub fn new(runner: R, store: Store, data_dir: impl Into<PathBuf>) -> Self {
        Self {
            planner: Planner::new(runner, store.clone(), data_dir),
            store,
        }
    }

    /// Turns a drop into proposals, which are kept for the user. When that fails, the drop says why and can
    /// be read again. `on_event` hears about each run and what it does.
    pub async fn read(
        &self,
        drop_id: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<InboxDrop, InboxError> {
        let dropped = self.store.get_drop(drop_id).await?;
        if dropped.state != InboxState::Unread {
            return Err(InboxError::ReadAlready);
        }
        match self.propose(&dropped, on_event).await {
            Ok(checked) => {
                let mut notes = checked.left_out;
                if checked.drafts.is_empty() {
                    notes.push("Claude Code found nothing here that is worth keeping.".into());
                }
                let store = &self.store;
                store
                    .save_proposals(drop_id, &checked.drafts, &notes)
                    .await?;
                Ok(store.get_drop(drop_id).await?)
            }
            Err(why) => {
                if !is_cancelled(&why) {
                    self.store
                        .set_drop_problem(drop_id, &why.to_string())
                        .await?;
                }
                Err(why)
            }
        }
    }

    async fn propose(
        &self,
        dropped: &InboxDrop,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<Checked, InboxError> {
        let workspace = self.store.get_workspace(&dropped.workspace_id).await?;
        let projects = self.store.list_projects(&workspace.id).await?;
        let items = self.store.list_library(&workspace.id).await?;
        let material = self.store.drop_material(&dropped.id).await?;
        let names = names_of(&projects);
        let known = KnownHere {
            items: &items,
            projects: &names,
            material: &material,
        };
        let check = |answer| usable(check_proposals(answer, known));
        let texts = [
            &library_text(&items, &names),
            &projects_text(&projects, &names),
            &material_text(&material),
        ];
        let texts = texts.map(String::as_str);
        let files = attachments(&material);
        let planner = &self.planner;
        let checked = planner.propose(&workspace, texts, files, check, on_event);
        Ok(checked.await?)
    }
}

fn is_cancelled(error: &InboxError) -> bool {
    let cancelled = RunExitStatus::Cancelled;
    matches!(error, InboxError::Run(PlanningError::Run { status, .. }) if *status == cancelled)
}

/// Leaves out proposals with secrets. An answer of which nothing is left is worth asking again.
fn usable(mut checked: Checked) -> Result<Checked, Rejected> {
    let (good, bad): (Vec<_>, Vec<_>) = checked.drafts.into_iter().partition(|d| !has_secret(d));
    checked.drafts = good.into_iter().map(without_secrets).collect();
    let why = "it would write a secret, or the place of one that was taken out.";
    let left_out = bad.iter().map(|d| {
        let title = mask(&d.title);
        format!("\"{title}\" was left out: {why}")
    });
    checked.left_out.extend(left_out);
    if checked.drafts.is_empty() && !checked.left_out.is_empty() {
        return Err(Rejected {
            reasons: checked.left_out,
        });
    }
    Ok(checked)
}

/// Whether something that would be written holds a secret, or the word that stands for one.
fn has_secret(draft: &ProposalDraft) -> bool {
    let bad = |text: &str| text.contains(HIDDEN) || mask(text) != text;
    let adds = match &draft.adds {
        Addition::Nothing => false,
        Addition::Item { body, .. } => {
            find_secret(body).is_some() || body.text().is_some_and(|t| t.contains(HIDDEN))
        }
        Addition::Decision { why, .. } => bad(why),
        Addition::Task {
            description,
            done_when,
            ..
        } => bad(description) || done_when.iter().any(|line| bad(line)),
        Addition::Link { note, .. } => bad(note),
    };
    adds || draft.edits.iter().any(|e| bad(&e.new))
}

/// A picture is not checked before Claude Code sees it, so the words that it copies from one are.
fn without_secrets(mut draft: ProposalDraft) -> ProposalDraft {
    for text in [&mut draft.title, &mut draft.excerpt, &mut draft.question] {
        *text = mask(text);
    }
    if let Some(overlap) = &mut draft.overlap {
        overlap.why = mask(&overlap.why);
        overlap.merge = mask(&overlap.merge);
    }
    draft
}
