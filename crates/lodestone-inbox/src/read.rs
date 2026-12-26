//! Lets Claude Code read what was dropped, and keeps what can be used of its answer.

use std::path::PathBuf;

use lodestone_context::secrets::mask;
use lodestone_domain::inbox::{
    check_alignment, check_proposals, Checked, KnownHere, NOTHING_FOUND, NOTHING_WISHED,
};
use lodestone_domain::text::visible;
use lodestone_domain::{InboxDrop, InboxKind, InboxState, ProposalDraft, RunExitStatus};
use lodestone_planner::answer::Rejected;
use lodestone_planner::run::{Planner, PlanningError, PlanningEvent};
use lodestone_planner::told::names_of;
use lodestone_runner::AgentRunner;
use lodestone_store::{Store, StoreError};

use crate::hidden::visible_draft;
use crate::known::{
    as_material, attachments, library_text, material_text, projects_text, that_fit,
};
use crate::secret::has_secret;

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
        let is_empty = dropped.kind != InboxKind::Alignment && dropped.proposals == 0;
        if dropped.state != InboxState::Unread && !is_empty {
            return Err(InboxError::ReadAlready);
        }
        let proposed = match dropped.kind {
            InboxKind::Dropped | InboxKind::Wish => self.propose(&dropped, on_event).await,
            InboxKind::Alignment => self.align(&dropped, on_event).await,
        };
        match proposed {
            Ok(checked) => {
                let mut notes = checked.left_out;
                if checked.drafts.is_empty() {
                    let nothing = match dropped.kind {
                        InboxKind::Dropped => NOTHING_FOUND,
                        InboxKind::Wish => NOTHING_WISHED,
                        InboxKind::Alignment => "Claude Code found nothing that it would change.",
                    };
                    notes.push(nothing.into());
                }
                let store = &self.store;
                store
                    .save_proposals(drop_id, &checked.drafts, &notes)
                    .await?;
                Ok(store.get_drop(drop_id).await?)
            }
            Err(why) => {
                if !is_cancelled(&why) {
                    // It can quote what Claude Code read in a picture.
                    let words = mask(&why.to_string());
                    self.store.set_drop_problem(drop_id, &words).await?;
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
        Ok(match dropped.kind {
            InboxKind::Wish => planner.wish(&workspace, texts, check, on_event).await?,
            _ => {
                planner
                    .propose(&workspace, texts, files, check, on_event)
                    .await?
            }
        })
    }

    /// Like [`Inbox::propose`], with the library itself as what is read.
    async fn align(
        &self,
        dropped: &InboxDrop,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<Checked, InboxError> {
        let workspace = self.store.get_workspace(&dropped.workspace_id).await?;
        let projects = self.store.list_projects(&workspace.id).await?;
        // What Claude Code has not read, it must not remove.
        let (items, others) = that_fit(self.store.list_library(&workspace.id).await?);
        let material = as_material(&items);
        let names = names_of(&projects);
        let known = KnownHere {
            items: &items,
            projects: &names,
            material: &material,
        };
        let check = |answer| usable(check_alignment(answer, known));
        let texts = [
            &library_text(&items, &names),
            &projects_text(&projects, &names),
        ];
        let texts = texts.map(String::as_str);
        let planner = &self.planner;
        let mut checked = planner.align(&workspace, texts, check, on_event).await?;
        if !others.is_empty() {
            let names = others.join("\", \"");
            let note =
                format!("The library is too long to be read at once. Not read: \"{names}\".");
            checked.left_out.push(note);
        }
        Ok(checked)
    }
}

fn is_cancelled(error: &InboxError) -> bool {
    let cancelled = RunExitStatus::Cancelled;
    matches!(error, InboxError::Run(PlanningError::Run { status, .. }) if *status == cancelled)
}

/// Leaves out proposals with secrets. An answer of which nothing is left is worth asking again.
fn usable(mut checked: Checked) -> Result<Checked, Rejected> {
    let mut seen = Vec::new();
    for draft in checked.drafts {
        let (draft, had_hidden) = visible_draft(draft);
        if had_hidden {
            let title = mask(&draft.title);
            checked.left_out.push(format!(
                "\"{title}\" had characters that nobody can see. They were taken out."
            ));
        }
        seen.push(draft);
    }
    let (good, bad): (Vec<_>, Vec<_>) = seen.into_iter().partition(|d| !has_secret(d));
    checked.drafts = good.into_iter().map(without_secrets).collect();
    let why = "it would write a secret, or the place of one that was taken out.";
    let left_out = bad.iter().map(|d| {
        let title = mask(&d.title);
        format!("\"{title}\" was left out: {why}")
    });
    checked.left_out.extend(left_out);
    for why in &mut checked.left_out {
        *why = visible(&mask(why));
    }
    if checked.drafts.is_empty() && !checked.left_out.is_empty() {
        return Err(Rejected {
            reasons: checked.left_out,
        });
    }
    Ok(checked)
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
