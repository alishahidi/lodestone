//! The runs in progress, so that quitting Lodestone also ends them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lodestone_runner::{CancelReason, Canceller};
use tokio::sync::watch;

/// Runs in progress by id. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct ActiveRuns {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Debug, Default)]
struct Inner {
    runs: HashMap<String, ActiveRun>,
    closing: bool,
}

#[derive(Debug, Default)]
struct ActiveRun {
    /// `None` while the run is starting.
    canceller: Option<Canceller>,
    /// Asked to stop. Kept, because Claude Code can start a second time, and heard by what is no
    /// run of it, such as a project's tests.
    stop: watch::Sender<bool>,
}

impl ActiveRun {
    fn cancel(&mut self) {
        self.stop.send_replace(true);
        if let Some(canceller) = &self.canceller {
            canceller.cancel(CancelReason::User);
        }
    }
}

impl ActiveRuns {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reserves an id for a run that is about to start. `None` when that id is already running
    /// or the app is closing. The run counts as active until the ticket is dropped.
    pub fn reserve(&self, id: &str) -> Option<RunTicket> {
        let mut inner = self.lock();
        if inner.closing || inner.runs.contains_key(id) {
            return None;
        }
        inner.runs.insert(id.to_owned(), ActiveRun::default());
        Some(RunTicket {
            runs: self.clone(),
            id: id.to_owned(),
        })
    }

    /// True while the id is reserved.
    pub fn is_active(&self, id: &str) -> bool {
        self.lock().runs.contains_key(id)
    }

    /// Cancels the run with this id, also when it is only about to start. False when there is none.
    pub fn cancel(&self, id: &str) -> bool {
        let mut inner = self.lock();
        let run = inner.runs.get_mut(id);
        let found = run.is_some();
        run.into_iter().for_each(ActiveRun::cancel);
        found
    }

    /// Cancels every run, refuses new ones, and waits until all have ended, at most `limit`.
    /// Returns false when some were still running then.
    pub async fn shut_down(&self, limit: Duration) -> bool {
        {
            let mut inner = self.lock();
            inner.closing = true;
            inner.runs.values_mut().for_each(ActiveRun::cancel);
        }
        let all_ended = async {
            while !self.lock().runs.is_empty() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(limit, all_ended).await.is_ok()
    }
}

/// Keeps a run listed as active. Dropping it removes the run.
#[derive(Debug)]
pub struct RunTicket {
    runs: ActiveRuns,
    id: String,
}

impl RunTicket {
    /// Adds the way to cancel the run, each time it starts. Cancels at once if that was asked for
    /// before, or if the app began to close.
    pub fn started(&self, canceller: Canceller) {
        let mut inner = self.runs.lock();
        let closing = inner.closing;
        let run = inner.runs.entry(self.id.clone()).or_default();
        run.canceller = Some(canceller);
        if closing || *run.stop.borrow() {
            run.cancel();
        }
    }
}

impl RunTicket {
    /// Becomes true when the run is asked to stop.
    pub fn stop_signal(&self) -> watch::Receiver<bool> {
        let mut inner = self.runs.lock();
        let run = inner.runs.entry(self.id.clone()).or_default();
        run.stop.subscribe()
    }
}

impl Drop for RunTicket {
    fn drop(&mut self) {
        self.runs.lock().runs.remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lodestone_domain::RunExitStatus;
    use lodestone_runner::fake::{FakeRunner, FakeScript};
    use lodestone_runner::{AgentRunner, RunSpec};

    #[test]
    fn an_id_runs_once_at_a_time() {
        let runs = ActiveRuns::default();
        let first = runs.reserve("a").unwrap();
        assert!(runs.reserve("a").is_none());
        assert!(runs.reserve("b").is_some());
        drop(first);
        assert!(runs.reserve("a").is_some());
    }

    #[tokio::test]
    async fn shut_down_ends_runs_and_refuses_new_ones() {
        let runs = ActiveRuns::default();
        let ticket = runs.reserve("a").unwrap();
        let slow = FakeScript::from_text("{}\n{}").with_delay(Duration::from_secs(60));
        let handle = FakeRunner::new([slow])
            .start(RunSpec::new("/", "x"))
            .unwrap();
        ticket.started(handle.canceller.clone());
        let run = tokio::spawn(async move {
            let outcome = handle.wait().await;
            drop(ticket);
            outcome
        });

        assert!(runs.shut_down(Duration::from_secs(5)).await);
        assert_eq!(run.await.unwrap().exit_status, RunExitStatus::Cancelled);
        assert!(runs.reserve("b").is_none());
    }

    #[tokio::test]
    async fn a_cancel_before_the_run_starts_is_not_lost() {
        let runs = ActiveRuns::default();
        assert!(!runs.cancel("a"));
        let ticket = runs.reserve("a").unwrap();
        let signal = ticket.stop_signal();
        assert!(!*signal.borrow());
        assert!(runs.cancel("a"));
        assert!(*signal.borrow());
        let handle = FakeRunner::new([FakeScript::from_text("{}")])
            .start(RunSpec::new("/", "x"))
            .unwrap();
        ticket.started(handle.canceller.clone());
        assert_eq!(handle.canceller.reason(), Some(CancelReason::User));

        // The next run with this id starts afresh.
        drop(ticket);
        let next = runs.reserve("a").unwrap();
        let handle = FakeRunner::new([FakeScript::from_text("{}")])
            .start(RunSpec::new("/", "x"))
            .unwrap();
        next.started(handle.canceller.clone());
        assert_eq!(handle.canceller.reason(), None);
    }

    #[tokio::test]
    async fn shut_down_does_not_wait_for_ever() {
        let runs = ActiveRuns::default();
        let _stuck = runs.reserve("a").unwrap();
        assert!(!runs.shut_down(Duration::from_millis(50)).await);
    }
}
