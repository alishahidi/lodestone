//! A run of Claude Code that is recorded in the database, with its usage and how it goes.

use lodestone_domain::{Run, RunExitStatus, Usage};
use lodestone_runner::{Activity, AgentRunner, Canceller, RunOutcome, RunSpec, RunnerEvent};
use lodestone_store::{NewRun, Store};
use tokio::sync::watch;

use crate::run::PlanningError;

/// What happens while Claude Code works.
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

/// Runs Claude Code and records the run. One that does not succeed is finished here and is an error.
/// A successful one is left open: the caller decides whether its result can be used, and finishes it.
pub async fn run_recorded<R: AgentRunner>(
    runner: &R,
    store: &Store,
    new_run: &NewRun,
    spec: RunSpec,
    on_event: &mut (impl FnMut(PlanningEvent) + Send),
) -> Result<(Run, RunOutcome), PlanningError> {
    let run = store.create_run(new_run).await?;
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
    });
    let (used, mut newest) = watch::channel(Usage::default());
    // The usage is kept as it grows: people look at it, and a run that is killed has used it too.
    let keep = async {
        while newest.changed().await.is_ok() {
            let usage = *newest.borrow_and_update();
            if let Err(e) = store.set_run_usage(&run.id, &usage).await {
                tracing::warn!(error = %e, "the usage of a run was not kept yet");
            }
        }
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
                _ => return,
            };
            let now = Activity::after(event);
            if now.is_some() && now != last {
                last.clone_from(&now);
                now.into_iter()
                    .for_each(|a| on_event(PlanningEvent::Doing(a)));
            }
        };
        handle.wait_with(heard).await
    };
    let (outcome, ()) = tokio::join!(work, keep);

    if let Some(session_id) = &outcome.session_id {
        store.set_run_session(&run.id, session_id).await?;
    }
    store.set_run_usage(&run.id, &outcome.usage).await?;
    if outcome.exit_status == RunExitStatus::Success {
        return Ok((run, outcome));
    }
    let status = outcome.exit_status;
    let message = outcome
        .error
        .unwrap_or_else(|| format!("The run ended: {status}."));
    finish(status, message.clone()).await?;
    Err(PlanningError::Run { status, message })
}
