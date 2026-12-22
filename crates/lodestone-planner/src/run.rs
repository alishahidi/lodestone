//! Planning runs: ask Claude Code without letting it change anything, check the answer, and ask once more when it is wrong.

use std::path::{Path, PathBuf};

use lodestone_domain::plan::{DocumentsAnswer, QuestionsAnswer, Roadmap, SizeAnswer};
use lodestone_domain::{JobSize, Project, Run, RunExitStatus, RunKind};
use lodestone_runner::{
    Activity, AgentRunner, Canceller, RunOutcome, RunSpec, RunnerError, RunnerEvent,
};
use lodestone_store::{new_id, NewRun, Store, StoreError};

use crate::answer::{
    documents_schema, questions_schema, read_documents, read_questions, read_roadmap, read_size,
    roadmap_schema, size_schema, Rejected,
};
use crate::documents::DocumentError;
use crate::templates::{LoadedTemplate, Template, TemplateError, Templates};

/// Why planning gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum PlanningError {
    /// The user's own prompt cannot be used. Nothing was run.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// Claude Code could not be started.
    #[error(transparent)]
    Start(#[from] RunnerError),
    /// The run did not finish: it failed, reached a limit or was cancelled.
    #[error("{message}")]
    Run {
        /// How it ended.
        status: RunExitStatus,
        /// Readable reason.
        message: String,
    },
    /// The second answer was wrong too.
    #[error(transparent)]
    Rejected(#[from] Rejected),
    /// A document could not be read or written.
    #[error(transparent)]
    Document(#[from] DocumentError),
    /// The run could not be recorded.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// What happens while Claude Code plans.
#[derive(Debug, Clone)]
pub enum PlanningEvent {
    /// A run started. There is a second one when the first answer is refused.
    Started {
        /// The way to stop it.
        canceller: Canceller,
    },
    /// Claude Code does something else than before.
    Doing(Activity),
}

/// What one kind of planning run needs.
struct Job {
    kind: RunKind,
    max_turns: u32,
    schema: String,
    template: Template,
}

/// Asks Claude Code to plan. Every run is recorded in the database with its usage and its log.
#[derive(Debug, Clone)]
pub struct Planner<R> {
    runner: R,
    pub(crate) store: Store,
    data_dir: PathBuf,
}

impl<R: AgentRunner> Planner<R> {
    /// `data_dir` is the app's data folder: it holds the run logs, and the user's own prompts.
    pub fn new(runner: R, store: Store, data_dir: impl Into<PathBuf>) -> Self {
        Self {
            runner,
            store,
            data_dir: data_dir.into(),
        }
    }

    /// Sizes a request. `on_event` hears about each run and what it does.
    pub async fn size(
        &self,
        project: &Project,
        request: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<SizeAnswer, PlanningError> {
        let job = Job {
            kind: RunKind::Route,
            max_turns: 20,
            schema: size_schema(),
            template: Template::Size,
        };
        let values = [("request", request)];
        self.ask(project, &job, &values, read_size, on_event).await
    }

    /// Asks what must be known before planning. `on_event` as in [`Planner::size`].
    pub async fn questions(
        &self,
        project: &Project,
        request: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<QuestionsAnswer, PlanningError> {
        let job = Job {
            kind: RunKind::Plan,
            max_turns: 40,
            schema: questions_schema(),
            template: Template::Questions,
        };
        let values = [("request", request)];
        self.ask(project, &job, &values, read_questions, on_event)
            .await
    }

    /// Writes the documents that guide the work. `answers` and `documents` are what was asked and
    /// what exists already, as text. `on_event` as in [`Planner::size`].
    pub async fn documents(
        &self,
        project: &Project,
        request: &str,
        answers: &str,
        documents: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<DocumentsAnswer, PlanningError> {
        let job = Job {
            kind: RunKind::Plan,
            max_turns: 60,
            schema: documents_schema(),
            template: Template::Documents,
        };
        let values = [
            ("request", request),
            ("answers", answers),
            ("documents", documents),
        ];
        self.ask(project, &job, &values, read_documents, on_event)
            .await
    }

    /// Plans milestones and tasks for a request of this size. `background` is what is decided
    /// already, as text. `on_event` as in [`Planner::size`].
    pub async fn roadmap(
        &self,
        project: &Project,
        request: &str,
        size: JobSize,
        background: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<Roadmap, PlanningError> {
        let job = Job {
            kind: RunKind::Plan,
            max_turns: 60,
            schema: roadmap_schema(),
            template: Template::Roadmap,
        };
        let values = [
            ("request", request),
            ("size", size.as_str()),
            ("background", background),
        ];
        let read = |json: &str| read_roadmap(json, size);
        self.ask(project, &job, &values, read, on_event).await
    }

    /// Runs the job, and once more with every reason when its answer is refused.
    async fn ask<T: Send>(
        &self,
        project: &Project,
        job: &Job,
        values: &[(&str, &str)],
        read: impl Fn(&str) -> Result<T, Rejected> + Send + Sync,
        mut on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let own = self.data_dir.join("prompts");
        let templates = Templates::new(Path::new(&project.root_path), own);
        // Both are read first, so that a broken one is found before any tokens are spent.
        let first = templates.load(job.template)?;
        let correct = templates.load(Template::Correct)?;

        let prompt = first.fill(values);
        let (answer, result) = self
            .try_once(project, job, &prompt, &read, &mut on_event)
            .await?;
        let rejected = match result {
            Ok(value) => return Ok(value),
            Err(rejected) => rejected,
        };
        let again = correction(&correct, &prompt, &answer, &rejected);
        let (_, result) = self
            .try_once(project, job, &again, &read, &mut on_event)
            .await?;
        Ok(result?)
    }

    /// One recorded run: the answer as text, and what reading it gave.
    async fn try_once<T: Send>(
        &self,
        project: &Project,
        job: &Job,
        prompt: &str,
        read: &(impl Fn(&str) -> Result<T, Rejected> + Send + Sync),
        on_event: &mut (impl FnMut(PlanningEvent) + Send),
    ) -> Result<(String, Result<T, Rejected>), PlanningError> {
        let spec = self.spec(project, job, prompt);
        let run = self.record_start(project, job, &spec).await?;
        let handle = match self.runner.start(spec) {
            Ok(handle) => handle,
            Err(e) => {
                let reason = e.to_string();
                self.store
                    .finish_run(&run.id, RunExitStatus::Failed, Some(&reason))
                    .await?;
                return Err(e.into());
            }
        };
        on_event(PlanningEvent::Started {
            canceller: handle.canceller.clone(),
        });
        let mut last = None;
        let outcome = handle
            .wait_with(|event| {
                let RunnerEvent::Stream { event } = event else {
                    return;
                };
                let now = Activity::after(event);
                if now.is_some() && now != last {
                    last.clone_from(&now);
                    now.into_iter()
                        .for_each(|a| on_event(PlanningEvent::Doing(a)));
                }
            })
            .await;

        self.record_usage(&run, &outcome).await?;
        if outcome.exit_status != RunExitStatus::Success {
            let status = outcome.exit_status;
            let message = outcome
                .error
                .unwrap_or_else(|| format!("The planning run ended: {status}."));
            self.store
                .finish_run(&run.id, status, Some(&message))
                .await?;
            return Err(PlanningError::Run { status, message });
        }
        let answer = answer_text(outcome);
        let result = read(&answer);
        // A run whose answer cannot be used did not succeed, whatever Claude Code reports.
        let (status, error) = match &result {
            Ok(_) => (RunExitStatus::Success, None),
            Err(rejected) => (RunExitStatus::Failed, Some(rejected.to_string())),
        };
        self.store
            .finish_run(&run.id, status, error.as_deref())
            .await?;
        Ok((answer, result))
    }

    fn spec(&self, project: &Project, job: &Job, prompt: &str) -> RunSpec {
        // Read-only, as every new spec.
        let mut spec = RunSpec::new(&project.root_path, prompt);
        spec.model = Some(project.settings.model_for(job.kind));
        spec.max_turns = Some(job.max_turns);
        // An empty name stands for no settings at all. A project's settings can start programs
        // (hooks, `apiKeyHelper`), whatever the tools are, and it may be a stranger's repository.
        spec.setting_sources = vec![String::new()];
        spec.json_schema = Some(job.schema.clone());
        let log_name = format!("{}.jsonl", new_id());
        spec.log_path = Some(self.data_dir.join("runs").join(log_name));
        spec
    }

    async fn record_start(
        &self,
        project: &Project,
        job: &Job,
        spec: &RunSpec,
    ) -> Result<Run, StoreError> {
        self.store
            .create_run(&NewRun {
                project_id: project.id.clone(),
                task_id: None,
                kind: job.kind,
                model: spec.model.clone().unwrap_or_default(),
                log_path: spec.log_path.as_ref().map(|p| p.display().to_string()),
            })
            .await
    }

    async fn record_usage(&self, run: &Run, outcome: &RunOutcome) -> Result<(), StoreError> {
        if let Some(session_id) = &outcome.session_id {
            self.store.set_run_session(&run.id, session_id).await?;
        }
        self.store.set_run_usage(&run.id, &outcome.usage).await
    }
}

/// The structured answer, or else the plain text: it may hold the same JSON, and if not, the
/// reason it is refused says so.
fn answer_text(outcome: RunOutcome) -> String {
    outcome
        .structured_output
        .map(|answer| answer.to_string())
        .or(outcome.result_text)
        .unwrap_or_default()
}

fn correction(
    template: &LoadedTemplate,
    prompt: &str,
    answer: &str,
    rejected: &Rejected,
) -> String {
    let problems: Vec<_> = rejected.reasons.iter().map(|r| format!("- {r}")).collect();
    template.fill(&[
        ("prompt", prompt),
        ("answer", answer),
        ("problems", &problems.join("\n")),
    ])
}
