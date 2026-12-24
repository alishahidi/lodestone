//! Plans a change set: Claude Code looks at the projects that the user chose, and says which of them change, what each has
//! to do, and what they agree on. Nothing of it starts before the user has approved it.

use std::path::Path;

use lodestone_context::secrets::mask;
use lodestone_domain::changes::answer::{check_change_set, ChangeSetAnswer};
use lodestone_domain::changes::check_request;
use lodestone_domain::links::in_words;
use lodestone_domain::messages::quoted;
use lodestone_domain::text::visible;
use lodestone_domain::{
    AttachedTo, ChangePlan, ChangeSet, ChangeSetState, Id, Project, ProjectLink, RunExitStatus,
};
use lodestone_runner::AgentRunner;
use lodestone_store::StoreError;

use crate::answer::Rejected;
use crate::attached::{for_a_plan, with_files};
use crate::run::{ChangeTexts, Planner, PlanningError, PlanningEvent};
use crate::told::{in_line, inside, names_of};

/// Why a change set was not planned. The texts are for people.
#[derive(Debug, thiserror::Error)]
pub enum ChangeSetError {
    /// Its tasks exist, so nothing can be planned any more.
    #[error("This change set is approved and can no longer be changed.")]
    Approved,
    /// Claude Code could not look into a project. Nothing was run.
    #[error("The folder of {name} is not there: {path}")]
    NoFolder {
        /// The project.
        name: String,
        /// Its folder.
        path: String,
    },
    /// The run gave no answer that can be used.
    #[error(transparent)]
    Run(#[from] PlanningError),
    /// The database said no.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl ChangeSetError {
    /// The user stopped it.
    fn is_cancel(&self) -> bool {
        let cancelled = RunExitStatus::Cancelled;
        matches!(self, Self::Run(PlanningError::Run { status, .. }) if *status == cancelled)
    }
}

impl<R: AgentRunner> Planner<R> {
    /// Plans a change set and keeps the plan. When that fails, the change set says why, and what it had stays. `on_event`
    /// as in [`Planner::size`].
    pub async fn plan_change_set(
        &self,
        id: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ChangeSet, ChangeSetError> {
        self.plan_it(id, None, on_event).await
    }

    /// Changes the plan of a change set as the user says in `wish`, and keeps what was said. Everything else as in
    /// [`Planner::plan_change_set`].
    pub async fn revise_change_set(
        &self,
        id: &str,
        wish: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ChangeSet, ChangeSetError> {
        let wish = check_request(wish).map_err(StoreError::Invalid)?;
        self.plan_it(id, Some(&wish), on_event).await
    }

    async fn plan_it(
        &self,
        id: &str,
        wish: Option<&str>,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ChangeSet, ChangeSetError> {
        let change = self.store.get_change_set(id).await?;
        if change.state == ChangeSetState::Approved {
            return Err(ChangeSetError::Approved);
        }
        if wish.is_some() && change.state != ChangeSetState::Planned {
            let why = "There is no plan yet that could be changed. Plan it first.";
            return Err(StoreError::Invalid(why.into()).into());
        }
        let planned = match self.propose_change(&change, wish, on_event).await {
            Ok((plan, reply)) => match wish {
                Some(wish) => {
                    self.store
                        .save_revised_plan(id, &plan, [wish, &reply])
                        .await
                }
                None => self.store.save_change_plan(id, &plan).await,
            }
            .map_err(Into::into),
            Err(why) => Err(why),
        };
        if let Err(why) = &planned {
            if !why.is_cancel() {
                // It can quote what Claude Code read in a file.
                let words = mask(&why.to_string());
                self.store.set_change_problem(id, &words).await?;
            }
        }
        planned
    }

    async fn propose_change(
        &self,
        change: &ChangeSet,
        wish: Option<&str>,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<(ChangePlan, String), ChangeSetError> {
        let workspace = self.store.get_workspace(&change.workspace_id).await?;
        let all = self.store.list_projects(&workspace.id).await?;
        let links = self.store.list_project_links(&workspace.id).await?;
        let names = names_of(&all);
        let is_chosen = |id: &Id| change.parts.iter().any(|p| p.project_id == *id);
        let chosen: Vec<&Project> = all.iter().filter(|p| is_chosen(&p.id)).collect();
        for project in &chosen {
            if !Path::new(&project.root_path).is_dir() {
                return Err(ChangeSetError::NoFolder {
                    name: project.name.clone(),
                    path: project.root_path.clone(),
                });
            }
        }
        let folders = chosen.iter().map(|p| p.root_path.clone().into()).collect();
        let touches = |l: &&ProjectLink| is_chosen(&l.from_id) || is_chosen(&l.to_id);
        let links = links_text(links.iter().filter(touches), &names);
        let to = AttachedTo::Change(change.id.clone());
        let material = self.store.attached_material(&to).await?;
        let request = for_a_plan(with_files(&change.request, &material), &material);
        let projects = projects_text(&chosen, &names);
        let own: Vec<_> = names
            .iter()
            .filter(|(id, _)| is_chosen(id))
            .cloned()
            .collect();
        let check = |answer: ChangeSetAnswer| {
            let answer = without_secrets(answer);
            let plan = check_change_set(&answer, &own).map_err(|problems| Rejected {
                reasons: problems.iter().map(ToString::to_string).collect(),
            })?;
            Ok((plan, answer.reply.trim().to_owned()))
        };
        let before = serde_json::to_string_pretty(&ChangeSetAnswer::of(change, &own))
            .map_err(|e| StoreError::Invalid(format!("The plan cannot be read: {e}")))?;
        let before = inside(&before);
        let texts = ChangeTexts {
            request: &request.text,
            projects: &projects,
            links: &links,
            again: wish.map(|wish| [before.as_str(), wish]),
        };
        Ok(self
            .change_set(&workspace, folders, texts, request.files, check, on_event)
            .await?)
    }
}

/// What goes into the prompts of other projects holds no secret of one of them.
fn without_secrets(mut answer: ChangeSetAnswer) -> ChangeSetAnswer {
    // A sign that nobody sees could stand in the middle of a secret and hide it.
    let hide = |text: &mut String| *text = mask(&visible(text));
    hide(&mut answer.title);
    hide(&mut answer.contract);
    hide(&mut answer.reply);
    for change in &mut answer.changes {
        hide(&mut change.why);
        hide(&mut change.task.title);
        hide(&mut change.task.description);
        change.task.acceptance_criteria.iter_mut().for_each(hide);
    }
    for same in &mut answer.unchanged {
        hide(&mut same.why);
    }
    answer
}

fn name_of<'a>(names: &'a [(Id, String)], id: &str) -> &'a str {
    let name = names.iter().find(|(own, _)| own == id);
    name.map_or("a project", |(_, name)| name)
}

/// The projects that can change, one line each, with their folders.
fn projects_text(projects: &[&Project], names: &[(Id, String)]) -> String {
    let line = |p: &&Project| {
        let start = format!("- {}, in `{}`", in_line(name_of(names, &p.id)), p.root_path);
        match p.stack_hint.trim() {
            "" => start,
            hint => format!("{start}: {}", in_line(hint)),
        }
    };
    projects.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// How the projects depend on each other, with what was agreed on before.
fn links_text<'a>(links: impl Iterator<Item = &'a ProjectLink>, names: &[(Id, String)]) -> String {
    let line = |l: &ProjectLink| {
        let [from, to] = [&l.from_id, &l.to_id].map(|id| in_line(name_of(names, id)));
        let start = format!("- {}: {}", in_words(l.kind, &from, &to), in_line(&l.title));
        match l.note.trim() {
            "" => start,
            note => format!("{start}\n{}", quoted(&inside(&mask(note)))),
        }
    };
    let lines: Vec<_> = links.map(line).collect();
    match lines.is_empty() {
        true => "Nobody has said how they depend on each other.".into(),
        false => lines.join("\n"),
    }
}
