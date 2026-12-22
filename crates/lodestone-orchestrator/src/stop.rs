//! The user's wish to stop a task, in whatever part of the work it is.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use lodestone_domain::RunExitStatus;
use lodestone_planner::run::{PlanningError, PlanningEvent};
use lodestone_runner::{CancelReason, Canceller};
use tokio::sync::watch;

/// Stops one task, once. Clones belong to the same task.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    asked: watch::Sender<bool>,
    /// The latest run of Claude Code for the task.
    run: Mutex<Option<Canceller>>,
}

impl Stop {
    /// Asks the task to stop: its run of Claude Code, and the project's own commands.
    pub fn ask(&self) {
        self.0.asked.send_replace(true);
        let run = self.0.run.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(run) = &*run {
            run.cancel(CancelReason::User);
        }
    }

    /// True once the task was asked to stop.
    pub fn is_asked(&self) -> bool {
        *self.0.asked.borrow()
    }

    /// Hears about the task's runs, so that asking also ends the one that goes on.
    pub fn follow(&self, event: &PlanningEvent) {
        let PlanningEvent::Started { canceller } = event else {
            return;
        };
        let mut run = self.0.run.lock().unwrap_or_else(PoisonError::into_inner);
        *run = Some(canceller.clone());
        if self.is_asked() {
            canceller.cancel(CancelReason::User);
        }
    }

    /// Fails when the task has to stop.
    pub fn check(&self) -> Result<(), PlanningError> {
        if self.is_asked() {
            return Err(stopped());
        }
        Ok(())
    }

    /// Does `work`, or drops it as soon as the task has to stop.
    pub async fn or<T>(&self, work: impl Future<Output = T> + Send) -> Result<T, PlanningError> {
        let mut signal = self.0.asked.subscribe();
        tokio::select! {
            biased;
            // It cannot fail: the sender lives as long as `self`.
            _ = signal.wait_for(|asked| *asked) => Err(stopped()),
            done = work => Ok(done),
        }
    }
}

fn stopped() -> PlanningError {
    PlanningError::Run {
        status: RunExitStatus::Cancelled,
        message: "The task was stopped.".into(),
    }
}
