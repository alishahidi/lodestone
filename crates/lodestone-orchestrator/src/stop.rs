//! The user's wish to stop a task, for the parts of it that are no run of Claude Code.

use std::future::Future;

use lodestone_domain::RunExitStatus;
use lodestone_planner::run::PlanningError;
use tokio::sync::watch;

/// Becomes true when the task has to stop.
#[derive(Debug, Clone)]
pub struct Stop(watch::Receiver<bool>);

impl Stop {
    /// Follows a signal.
    pub fn new(signal: watch::Receiver<bool>) -> Self {
        Self(signal)
    }

    /// One that never comes.
    pub fn never() -> Self {
        Self(watch::channel(false).1)
    }

    /// Fails when the task has to stop.
    pub fn check(&self) -> Result<(), PlanningError> {
        if *self.0.borrow() {
            return Err(stopped());
        }
        Ok(())
    }

    /// Does `work`, or drops it as soon as the task has to stop.
    pub async fn or<T>(&self, work: impl Future<Output = T> + Send) -> Result<T, PlanningError> {
        let mut signal = self.0.clone();
        let wait = async {
            if signal.wait_for(|stop| *stop).await.is_err() {
                // Nobody is left who could ask.
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            biased;
            () = wait => Err(stopped()),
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
