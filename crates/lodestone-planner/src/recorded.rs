//! A run of Claude Code that is recorded in the database, with its usage and how it goes.

use lodestone_budget::{family, standing, workspace_standing, Blocked, Period, Standing};
use lodestone_context::secrets::mask;
use lodestone_domain::{RunExitStatus, RunKind, Usage};
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::{
    Activity, AgentRunner, CancelReason, Canceller, RunOutcome, RunSpec, RunnerEvent, Steering,
};
use lodestone_store::{event_kinds, now_ms, NewEvent, NewRun, NewWorkspaceRun, Store, StoreError};
use serde_json::json;
use tokio::sync::watch;

use crate::run::PlanningError;

/// What happens while Claude Code works.
#[derive(Debug, Clone)]
pub enum PlanningEvent {
    /// A run started. There is a second one when the first answer is refused.
    Started {
        /// Its id. Its log is found by it.
        run_id: String,
        /// The way to stop it.
        canceller: Canceller,
        /// The way to talk to it, when it takes messages.
        steering: Option<Steering>,
    },
    /// The session has read a message of the user, with this id.
    Heard(String),
    /// The same error came back too often, and the run is stopped for it.
    Circles {
        /// The line that tells what went wrong, without secrets. Empty when the error had no words.
        error: String,
        /// How often it came.
        count: u32,
        /// The tool call that failed with it first.
        first_call: String,
    },
    /// Claude Code does something else than before.
    Doing(Activity),
    /// It said something, used a tool, or has the result of one.
    Step(StreamEvent),
}

/// A new run, and with it whose limits count for it and where it is kept.
#[derive(Debug, Clone)]
pub enum NewRecord {
    /// For a project, or for one of its tasks.
    Project(NewRun),
    /// For a workspace as a whole.
    Workspace(NewWorkspaceRun),
}

impl From<NewRun> for NewRecord {
    fn from(run: NewRun) -> Self {
        Self::Project(run)
    }
}

impl NewRecord {
    fn kind(&self) -> RunKind {
        match self {
            Self::Project(run) => run.kind,
            Self::Workspace(run) => run.kind,
        }
    }

    fn model(&mut self) -> &mut String {
        match self {
            Self::Project(run) => &mut run.model,
            Self::Workspace(run) => &mut run.model,
        }
    }

    /// The project and the task it is about.
    fn about(&self) -> (Option<&str>, Option<&str>) {
        match self {
            Self::Project(run) => (Some(&run.project_id), run.task_id.as_deref()),
            Self::Workspace(_) => (None, None),
        }
    }

    /// Where its project and its task, or its workspace, stand against their limits now.
    async fn standing(&self, store: &Store) -> Result<Standing, StoreError> {
        let now = Period::now();
        match self {
            Self::Project(run) => {
                standing(store, &run.project_id, run.task_id.as_deref(), now).await
            }
            Self::Workspace(run) => workspace_standing(store, &run.workspace_id, now).await,
        }
    }

    async fn create(self, store: &Store) -> Result<Recorded, StoreError> {
        let (id, of_workspace) = match &self {
            Self::Project(run) => (store.create_run(run).await?.id, false),
            Self::Workspace(run) => (store.create_workspace_run(run).await?, true),
        };
        Ok(Recorded { id, of_workspace })
    }
}

/// A run that is kept in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// Its id.
    pub id: String,
    /// Whether it belongs to a workspace and not to a project.
    of_workspace: bool,
}

impl Recorded {
    /// Marks it finished. A run ends once.
    pub async fn finish(
        &self,
        store: &Store,
        status: RunExitStatus,
        error: Option<&str>,
    ) -> Result<(), StoreError> {
        if self.of_workspace {
            return store.finish_workspace_run(&self.id, status, error).await;
        }
        store.finish_run(&self.id, status, error).await.map(drop)
    }

    async fn set_usage(&self, store: &Store, usage: &Usage) -> Result<(), StoreError> {
        match self.of_workspace {
            true => store.set_workspace_run_usage(&self.id, usage).await,
            false => store.set_run_usage(&self.id, usage).await,
        }
    }

    async fn set_model(&self, store: &Store, model: &str) -> Result<(), StoreError> {
        match self.of_workspace {
            true => store.set_workspace_run_model(&self.id, model).await,
            false => store.set_run_model(&self.id, model).await,
        }
    }
}

/// Asks the budget whether a run may start. Near a limit it gets a cheaper model, and the activity
/// says so.
async fn ask_budget(
    store: &Store,
    run: &mut NewRecord,
    spec: &mut RunSpec,
) -> Result<(), PlanningError> {
    let standing = run.standing(store).await?;
    let kind = run.kind();
    let Some(model) = standing.for_run(kind, run.model())? else {
        return Ok(());
    };
    let near = standing.strictest();
    let from = std::mem::replace(run.model(), model.to_owned());
    let (project_id, task_id) = run.about();
    let event = NewEvent::new(
        event_kinds::BUDGET_THRESHOLD,
        project_id,
        task_id,
        json!({
            "scope": near.map(|l| l.scope),
            "percent": near.map(|l| l.percent),
            "from": from,
            "to": model,
        }),
    );
    store.append_event(&event).await?;
    spec.model = Some(model.to_owned());
    Ok(())
}

/// The longest limit that can be: a week, and a day more.
const LONGEST_LIMIT_MS: i64 = 8 * 24 * 60 * 60 * 1_000;

/// When the limit ends that ended this run. `None` for any other end, and for a time that makes no sense.
fn plan_limit(outcome: &RunOutcome, now: i64) -> Option<i64> {
    let ended = outcome.exit_status == RunExitStatus::Failed;
    let until = outcome.limited_until.filter(|_| ended)?;
    (now..now.saturating_add(LONGEST_LIMIT_MS))
        .contains(&until)
        .then_some(until)
}

/// Runs Claude Code and records the run, when the budget allows it. At a limit it is
/// stopped. One that does not succeed is finished here and is an error.
/// A successful one is left open: the caller decides whether its result can be used, and finishes it.
pub async fn run_recorded<R: AgentRunner>(
    runner: &R,
    store: &Store,
    new_run: impl Into<NewRecord>,
    mut spec: RunSpec,
    on_event: &mut (impl FnMut(PlanningEvent) + Send),
) -> Result<(Recorded, RunOutcome), PlanningError> {
    let mut new_run = new_run.into();
    ask_budget(store, &mut new_run, &mut spec).await?;
    let asked = new_run.model().clone();
    let run = new_run.clone().create(store).await?;
    let run = &run;
    let finish =
        |status, message: String| async move { run.finish(store, status, Some(&message)).await };
    let handle = match runner.start(spec) {
        Ok(handle) => handle,
        Err(e) => {
            finish(RunExitStatus::Failed, e.to_string()).await?;
            return Err(e.into());
        }
    };
    on_event(PlanningEvent::Started {
        run_id: run.id.clone(),
        canceller: handle.canceller.clone(),
        steering: handle.steering.clone(),
    });
    let (used, mut newest) = watch::channel(Usage::default());
    let canceller = handle.canceller.clone();
    // The usage is kept as it grows: people look at it, and a run that is killed has used it too.
    // And other runs count against the same limits.
    let keep = async {
        let mut blocked: Option<Blocked> = None;
        while newest.changed().await.is_ok() {
            let usage = *newest.borrow_and_update();
            if let Err(e) = run.set_usage(store, &usage).await {
                tracing::warn!(error = %e, "the usage of a run was not kept yet");
            }
            match new_run.standing(store).await.map(|s| s.may_go_on()) {
                Ok(Ok(())) => {}
                Ok(Err(why)) => {
                    canceller.cancel(CancelReason::BudgetStop);
                    blocked = blocked.or(Some(why));
                }
                Err(e) => tracing::warn!(error = %e, "the budget of a run was not checked"),
            }
        }
        blocked
    };
    let mut last = None;
    let work = async {
        // Ends with the run, and `keep` with it.
        let used = used;
        let heard = |event: &RunnerEvent| {
            let event = match event {
                RunnerEvent::Stream { event } => event,
                RunnerEvent::Usage { usage } => {
                    used.send_replace(*usage);
                    return;
                }
                RunnerEvent::Heard { message_id } => {
                    on_event(PlanningEvent::Heard(message_id.clone()));
                    return;
                }
                RunnerEvent::Circles {
                    error,
                    count,
                    first_call,
                } => {
                    on_event(PlanningEvent::Circles {
                        error: mask(error),
                        count: *count,
                        first_call: first_call.clone(),
                    });
                    return;
                }
                _ => return,
            };
            if matches!(
                event,
                StreamEvent::Text { .. }
                    | StreamEvent::ToolUse { .. }
                    | StreamEvent::ToolResult { .. }
            ) {
                on_event(PlanningEvent::Step(event.clone()));
            }
            let now = Activity::after(event);
            if now.is_some() && now != last {
                last.clone_from(&now);
                now.into_iter()
                    .for_each(|a| on_event(PlanningEvent::Doing(a)));
            }
        };
        handle.wait_with(heard).await
    };
    let (outcome, blocked) = tokio::join!(work, keep);

    // Only the session of a task can go on.
    if let Some(session_id) = outcome.session_id.as_ref().filter(|_| !run.of_workspace) {
        store.set_run_session(&run.id, session_id).await?;
    }
    let answered = outcome.model.as_deref();
    if let Some(model) = answered.filter(|m| family(m) != family(&asked)) {
        run.set_model(store, model).await?;
    }
    run.set_usage(store, &outcome.usage).await?;
    if outcome.exit_status == RunExitStatus::Success {
        return Ok((run.clone(), outcome));
    }
    let status = outcome.exit_status;
    if let Some(why) = blocked.filter(|_| status == RunExitStatus::BudgetStopped) {
        finish(status, why.to_string()).await?;
        return Err(why.into());
    }
    if let Some(until) = plan_limit(&outcome, now_ms()) {
        let message = format!(
            "The limit of your Claude plan is reached. It ends {}.",
            lodestone_budget::moment(until)
        );
        // Its session is whole, like one that the user paused.
        finish(RunExitStatus::Paused, message.clone()).await?;
        return Err(PlanningError::PlanLimit { until, message });
    }
    // It can repeat what a program printed.
    let message = outcome
        .error
        .map_or_else(|| format!("The run ended: {status}."), |error| mask(&error));
    finish(status, message.clone()).await?;
    Err(PlanningError::Run { status, message })
}
