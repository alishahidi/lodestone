//! A run of Claude Code that is recorded in the database, with its usage and how it goes.

use lodestone_budget::{family, standing, Blocked, Period, Standing};
use lodestone_context::secrets::mask;
use lodestone_domain::{Run, RunExitStatus, Usage};
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::{
    Activity, AgentRunner, CancelReason, Canceller, RunOutcome, RunSpec, RunnerEvent, Steering,
};
use lodestone_store::{event_kinds, NewEvent, NewRun, Store, StoreError};
use serde_json::json;
use tokio::sync::watch;

use crate::run::PlanningError;

/// What happens while Claude Code works.
#[derive(Debug, Clone)]
pub enum PlanningEvent {
    /// A run started. There is a second one when the first answer is refused.
    Started {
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

/// Where the project of a run, and its task, stand against their limits now.
async fn standing_of(store: &Store, run: &NewRun) -> Result<Standing, StoreError> {
    standing(
        store,
        &run.project_id,
        run.task_id.as_deref(),
        Period::now(),
    )
    .await
}

/// Asks the budget whether a run may start. Near a limit it gets a cheaper model, and the activity
/// says so.
async fn ask_budget(
    store: &Store,
    run: &mut NewRun,
    spec: &mut RunSpec,
) -> Result<(), PlanningError> {
    let standing = standing_of(store, run).await?;
    let Some(model) = standing.for_run(run.kind, &run.model)? else {
        return Ok(());
    };
    let near = standing.strictest();
    let event = NewEvent::new(
        event_kinds::BUDGET_THRESHOLD,
        Some(&run.project_id),
        run.task_id.as_deref(),
        json!({
            "scope": near.map(|l| l.scope),
            "percent": near.map(|l| l.percent),
            "from": run.model,
            "to": model,
        }),
    );
    store.append_event(&event).await?;
    run.model = model.to_owned();
    spec.model = Some(model.to_owned());
    Ok(())
}

/// Runs Claude Code and records the run, when the budget allows it. At a limit it is
/// stopped. One that does not succeed is finished here and is an error.
/// A successful one is left open: the caller decides whether its result can be used, and finishes it.
pub async fn run_recorded<R: AgentRunner>(
    runner: &R,
    store: &Store,
    mut new_run: NewRun,
    mut spec: RunSpec,
    on_event: &mut (impl FnMut(PlanningEvent) + Send),
) -> Result<(Run, RunOutcome), PlanningError> {
    ask_budget(store, &mut new_run, &mut spec).await?;
    let run = store.create_run(&new_run).await?;
    let finish = |status, message: String| {
        let id = run.id.clone();
        async move { store.finish_run(&id, status, Some(&message)).await }
    };
    let handle = match runner.start(spec) {
        Ok(handle) => handle,
        Err(e) => {
            finish(RunExitStatus::Failed, e.to_string()).await?;
            return Err(e.into());
        }
    };
    on_event(PlanningEvent::Started {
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
            if let Err(e) = store.set_run_usage(&run.id, &usage).await {
                tracing::warn!(error = %e, "the usage of a run was not kept yet");
            }
            match standing_of(store, &new_run).await.map(|s| s.may_go_on()) {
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

    if let Some(session_id) = &outcome.session_id {
        store.set_run_session(&run.id, session_id).await?;
    }
    let answered = outcome.model.as_deref();
    if let Some(model) = answered.filter(|m| family(m) != family(&new_run.model)) {
        store.set_run_model(&run.id, model).await?;
    }
    store.set_run_usage(&run.id, &outcome.usage).await?;
    if outcome.exit_status == RunExitStatus::Success {
        return Ok((run, outcome));
    }
    let status = outcome.exit_status;
    if let Some(why) = blocked.filter(|_| status == RunExitStatus::BudgetStopped) {
        finish(status, why.to_string()).await?;
        return Err(why.into());
    }
    // It can repeat what a program printed.
    let message = outcome
        .error
        .map_or_else(|| format!("The run ended: {status}."), |error| mask(&error));
    finish(status, message.clone()).await?;
    Err(PlanningError::Run { status, message })
}
