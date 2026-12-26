//! The user's wish to stop a task, in whatever part of the work it is.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use lodestone_domain::RunExitStatus;
use lodestone_planner::run::{PlanningError, PlanningEvent};
use lodestone_runner::{CancelReason, Canceller, Message, Steering};
use tokio::sync::watch;

/// Stops one task, once. Clones belong to the same task.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    asked: watch::Sender<bool>,
    /// The session is to stop after its step, and no other one may start.
    pausing: AtomicBool,
    /// It pauses only because everything does.
    with_all: AtomicBool,
    /// What the user said when they cancelled the task.
    cancelled: OnceLock<String>,
    /// The latest run of Claude Code for the task.
    run: Mutex<Current>,
}

/// The way to reach the latest run.
#[derive(Debug, Default)]
struct Current {
    canceller: Option<Canceller>,
    /// Only for a run that takes messages.
    steering: Option<Steering>,
    /// What was said while nobody could hear it. The next session is told.
    unsaid: Vec<Message>,
}

impl Stop {
    /// Asks the task to stop: its run of Claude Code, and the project's own commands.
    pub fn ask(&self) {
        self.0.asked.send_replace(true);
        let run = self.0.run.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(canceller) = &run.canceller {
            canceller.cancel(CancelReason::User);
        }
    }

    /// Lets the session finish its step, then stops it. Without a session, none starts.
    pub(crate) fn pause(&self) {
        let run = self.0.run.lock().unwrap_or_else(PoisonError::into_inner);
        self.0.pausing.store(true, Ordering::SeqCst);
        if let Some(steering) = &run.steering {
            steering.pause();
        }
    }

    /// The same, because everything pauses. A task that the user paused alone stays so.
    pub(crate) fn pause_with_all(&self) {
        if !self.is_pausing() {
            self.0.with_all.store(true, Ordering::SeqCst);
            self.pause();
        }
    }

    /// True when it pauses only because everything does.
    pub(crate) fn is_with_all(&self) -> bool {
        self.0.with_all.load(Ordering::SeqCst)
    }

    /// Ends the work at once, for good: a person has to decide how it goes on.
    pub(crate) fn cancel(&self, why: String) {
        // The first reason counts.
        let _ = self.0.cancelled.set(why);
        self.ask();
    }

    /// Why the user cancelled the task, if they did.
    pub(crate) fn cancelled(&self) -> Option<&str> {
        self.0.cancelled.get().map(String::as_str)
    }

    /// True once the task was asked to pause.
    pub(crate) fn is_pausing(&self) -> bool {
        self.0.pausing.load(Ordering::SeqCst)
    }

    /// Fails when no session may start.
    pub(crate) fn check_pause(&self) -> Result<(), PlanningError> {
        if self.is_pausing() {
            return Err(PlanningError::Run {
                status: RunExitStatus::Paused,
                message: "The task was paused.".into(),
            });
        }
        Ok(())
    }

    /// Says something to the session that works on the task, or to the next one.
    pub(crate) fn say(&self, message: Message) {
        let mut run = self.0.run.lock().unwrap_or_else(PoisonError::into_inner);
        let steering = run.steering.as_ref();
        if !steering.is_some_and(|s| s.say(message.clone())) {
            run.unsaid.push(message);
        }
    }

    /// True once the task was asked to stop.
    pub fn is_asked(&self) -> bool {
        *self.0.asked.borrow()
    }

    /// Hears about the task's runs, so that asking also ends the one that goes on.
    pub fn follow(&self, event: &PlanningEvent) {
        let PlanningEvent::Started {
            canceller,
            steering,
            ..
        } = event
        else {
            return;
        };
        let mut run = self.0.run.lock().unwrap_or_else(PoisonError::into_inner);
        run.canceller = Some(canceller.clone());
        run.steering.clone_from(steering);
        if let Some(steering) = steering {
            for message in run.unsaid.drain(..) {
                steering.say(message);
            }
            if self.is_pausing() {
                steering.pause();
            }
        }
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
