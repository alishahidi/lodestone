//! Closing the window while something runs, or while it holds words that are on no disk: the user is asked first. A stop
//! signal and the end of the desktop's session do not come through here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lodestone_runner::CANCEL_GRACE;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, CloseRequestApi, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_specta::Event;
use tokio::sync::watch;

use crate::active_runs::Job;
use crate::events::CloseAskedEvent;
use crate::state::AppState;

/// How long the window may take to show the question. After that it crashed or hangs, and the desktop asks.
pub const SHOW_LIMIT: Duration = Duration::from_secs(3);
/// How long it may take to look what runs.
const LOOK_LIMIT: Duration = Duration::from_secs(2);
/// A little longer than a run needs to be stopped the hard way.
const STOP_LIMIT: Duration = CANCEL_GRACE.saturating_add(Duration::from_secs(3));

/// What would be stopped now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct AtWork {
    /// How many things run.
    pub count: usize,
    /// What they are, as a sentence. Empty when nothing runs.
    pub what: String,
}

impl AtWork {
    /// When it cannot be found out in time.
    fn unknown() -> Self {
        Self {
            count: 1,
            what: "Something may still be worked on.".into(),
        }
    }

    /// `things` are how many there are of a kind, one of them in words, and several.
    fn of(things: &[(usize, &str, &str)]) -> Self {
        let there = things.iter().filter(|(count, ..)| *count > 0);
        let named: Vec<String> = there
            .map(|(count, one, more)| match count {
                1 => (*one).to_owned(),
                _ => format!("{count} {more}"),
            })
            .collect();
        let count = things.iter().map(|(count, ..)| count).sum();
        let verb = if count == 1 { "is" } else { "are" };
        let what = match named.split_last() {
            None => String::new(),
            Some((one, [])) => format!("{one} {verb} being worked on."),
            Some((last, others)) => {
                format!("{} and {last} {verb} being worked on.", others.join(", "))
            }
        };
        let mut letters = what.chars();
        let what = letters.next().map_or(String::new(), |first| {
            first.to_uppercase().chain(letters).collect()
        });
        Self { count, what }
    }
}

/// Counts everything that Lodestone does for the user now.
pub async fn at_work(state: &AppState) -> AtWork {
    let (ids, checks) = state.work.under_way().await;
    let (mut tasks, mut research) = (0, 0);
    for id in &ids {
        // One that cannot be read runs all the same.
        let task = state.store.get_task(id).await;
        match task.is_ok_and(|t| t.is_research()) {
            true => research += 1,
            false => tasks += 1,
        }
    }
    let jobs = state.runs.jobs();
    let count = |job: Job| jobs.iter().filter(|j| **j == job).count();
    AtWork::of(&[
        (tasks, "a task", "tasks"),
        (research, "a research task", "research tasks"),
        (count(Job::Planning), "a plan", "plans"),
        (
            count(Job::PlanningTogether),
            "a plan for several projects",
            "plans for several projects",
        ),
        (
            count(Job::Sizing),
            "the size of a request",
            "sizes of requests",
        ),
        (
            count(Job::Reading),
            "something from the Inbox",
            "things from the Inbox",
        ),
        (
            checks,
            "a check of several projects together",
            "checks of several projects together",
        ),
        (
            count(Job::Walking),
            "a request with steps",
            "requests with steps",
        ),
        (
            count(Job::LookingAtCode),
            "a look at your code",
            "looks at your code",
        ),
        (count(Job::Trial), "a test run", "test runs"),
    ])
}

/// The same, in time for somebody who waits. What cannot be counted counts as running.
async fn at_work_soon(state: &AppState) -> AtWork {
    let looked = tokio::time::timeout(LOOK_LIMIT, at_work(state)).await;
    looked.unwrap_or_else(|_| AtWork::unknown())
}

/// What the user answers. "Stay open" needs nobody but the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CloseAnswer {
    /// Stop everything, then close.
    Stop,
    /// Close when nothing runs, and lose what was typed. While something runs the question comes again.
    Close,
}

/// How far the closing of the window is.
#[derive(Debug, Default)]
pub struct Closing {
    /// Grows each time the window shows the question.
    shown: watch::Sender<u64>,
    /// A click waits for the window to show the question, or for the answer beside it.
    is_asking: AtomicBool,
    is_stopping: AtomicBool,
    /// The window holds words that would be lost with it.
    holds_words: AtomicBool,
}

impl Closing {
    /// The user can read the question in the window.
    pub fn is_shown(&self) {
        self.shown.send_modify(|times| *times += 1);
    }

    /// Whether something was typed that is never written to the disk, and would be lost. The words stay in the window.
    pub fn holds_words(&self, holds: bool) {
        self.holds_words.store(holds, Ordering::Release);
    }
}

/// The window, as far as closing it goes.
pub trait Window: Send + Sync {
    /// Asks in the window. It answers with [`Closing::is_shown`] and with [`answer`].
    fn ask(&self, at_work: AtWork);
    /// Asks beside the window. True when everything may be stopped.
    fn ask_outside(&self, at_work: AtWork) -> impl std::future::Future<Output = bool> + Send;
    /// Closes it without any question.
    fn close(&self);
}

/// The user wants to close the window: closes it when nothing runs and nothing would be lost, and asks otherwise. When the
/// question is there already, it stays as it is. The window has to say again that it shows it, because it can hang by now.
pub async fn close_or_ask(state: &AppState, closing: &Closing, window: &impl Window) {
    let may_lose = !closing.holds_words.load(Ordering::Acquire);
    close_unless(state, closing, window, may_lose).await;
}

/// The same. `may_lose` says that nothing was typed, or that the user knows that it is lost.
async fn close_unless(state: &AppState, closing: &Closing, window: &impl Window, may_lose: bool) {
    if closing.is_stopping.load(Ordering::Acquire) {
        return;
    }
    let at_work = at_work_soon(state).await;
    if at_work.count == 0 && may_lose {
        window.close();
        return;
    }
    if closing.is_asking.swap(true, Ordering::AcqRel) {
        return;
    }
    let may_stop = ask(closing, window, at_work).await;
    closing.is_asking.store(false, Ordering::Release);
    if may_stop {
        stop_and_close(state, closing, window).await;
    }
}

/// Asks in the window, or beside it when the window does not show the question. True when the answer came beside it, and
/// everything may be stopped.
async fn ask(closing: &Closing, window: &impl Window, at_work: AtWork) -> bool {
    let mut shown = closing.shown.subscribe();
    window.ask(at_work.clone());
    let is_shown = tokio::time::timeout(SHOW_LIMIT, shown.changed()).await;
    if is_shown.is_ok() {
        return false;
    }
    tracing::warn!("the window does not answer, so the desktop asks");
    window.ask_outside(at_work).await
}

/// Does what the user answered. It ends when the window closes, or when the question is asked again.
pub async fn answer(
    state: &AppState,
    closing: &Closing,
    window: &impl Window,
    answer: CloseAnswer,
) {
    match answer {
        CloseAnswer::Stop => stop_and_close(state, closing, window).await,
        CloseAnswer::Close => close_unless(state, closing, window, true).await,
    }
}

async fn stop_and_close(state: &AppState, closing: &Closing, window: &impl Window) {
    if !closing.is_stopping.swap(true, Ordering::AcqRel) {
        stop_all(state).await;
        window.close();
    }
}

/// Stops everything and waits until it has ended. Nothing starts any more.
pub async fn stop_all(state: &AppState) {
    let (runs, work) = (&state.runs, &state.work);
    let ended = tokio::join!(runs.shut_down(STOP_LIMIT), work.shut_down(STOP_LIMIT));
    if ended != (true, true) {
        tracing::error!("some Claude Code runs did not end");
    }
}

impl Window for AppHandle {
    fn ask(&self, at_work: AtWork) {
        if let Err(e) = (CloseAskedEvent { at_work }).emit(self) {
            tracing::warn!(error = %e, "failed to emit close:asked");
        }
    }

    async fn ask_outside(&self, at_work: AtWork) -> bool {
        let (answer, answered) = tokio::sync::oneshot::channel();
        let (text, close) = match at_work.count {
            0 => (
                "What you typed is not sent or saved, and would be lost.".to_owned(),
                "Close and lose it",
            ),
            _ => (
                format!("{} Stop and close Lodestone?", at_work.what),
                "Stop and close",
            ),
        };
        let (stop, stay) = (close.to_owned(), "Stay open".to_owned());
        self.dialog()
            .message(text)
            .title("Close Lodestone?")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(stop, stay))
            .show(move |may_stop| {
                let _ = answer.send(may_stop);
            });
        answered.await.unwrap_or(false)
    }

    fn close(&self) {
        for window in self.webview_windows().values() {
            if let Err(e) = window.destroy() {
                tracing::error!(error = %e, "the window did not close");
            }
        }
    }
}

/// The desktop wants to close the window. It is held back, because looking what runs takes a moment, and closed at once
/// when that is nothing.
pub fn requested(app: &AppHandle, api: &CloseRequestApi) {
    // Without a database, only the reason for that is shown.
    if app.try_state::<AppState>().is_none() {
        return;
    }
    api.prevent_close();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        close_or_ask(&app.state::<AppState>(), &app.state::<Closing>(), &app).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_is_said_in_words() {
        let say = |tasks, plans, checks| {
            let what = AtWork::of(&[
                (tasks, "a task", "tasks"),
                (plans, "a plan", "plans"),
                (checks, "a check", "checks"),
            ]);
            (what.count, what.what)
        };
        for (things, expected) in [
            (say(0, 0, 0), (0, "")),
            (say(1, 0, 0), (1, "A task is being worked on.")),
            (say(3, 0, 0), (3, "3 tasks are being worked on.")),
            (say(2, 1, 0), (3, "2 tasks and a plan are being worked on.")),
            (
                say(1, 2, 1),
                (4, "A task, 2 plans and a check are being worked on."),
            ),
        ] {
            assert_eq!((things.0, things.1.as_str()), expected);
        }
    }
}
