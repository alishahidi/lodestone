//! Tells the user on their desktop that a task needs them, a plan is finished, or work stopped, while they do something
//! else. What was told is in the database, so nothing is told twice, also after a restart.

#[cfg(target_os = "linux")]
mod front;
#[cfg(target_os = "linux")]
mod session_bus;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lodestone_orchestrator::news::{news, Happened, News};
use lodestone_store::{Store, StoreResult};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::events::OpenPlaceEvent;

/// App-settings key for whether the user wants them.
const ON_KEY: &str = "desktop_notifications";
/// App-settings key for the ids of what the user knows already.
const TOLD_KEY: &str = "desktop_notifications_told";
/// How often the database is asked. The questions of sessions come from other processes, so no event tells of them.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// What happens within this time comes together.
const GATHER: Duration = Duration::from_secs(5);

/// One notification. Other people can see it, so it holds nothing private: no names and no texts of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The line that stands out.
    pub title: String,
    /// More of it. Often empty.
    pub body: String,
    /// The path in the app that a click opens. Made of ids only.
    pub place: String,
}

impl Note {
    /// One that the user sends to see how they look.
    pub fn trial() -> Self {
        Self {
            title: "Lodestone can reach you here".into(),
            body: "You hear when a task needs you, a plan is finished or work stopped.".into(),
            place: "/settings".into(),
        }
    }

    /// Several news in one.
    fn of(news: &[News]) -> Self {
        let mut tasks = BTreeSet::new();
        let (mut requests, mut finished, mut stopped) = (0, 0, 0);
        for one in news {
            match &one.what {
                Happened::NeedsYou { key, .. } => {
                    tasks.insert(key.as_str());
                }
                Happened::RequestNeedsYou { .. } => requests += 1,
                Happened::Finished { .. } | Happened::ChangeFinished { .. } => finished += 1,
                Happened::Stopped { .. } => stopped += 1,
            }
        }
        let needs = match tasks.first() {
            Some(key) if tasks.len() == 1 => format!("{key} needs you"),
            _ => format!("{} tasks need you", tasks.len()),
        };
        let ends = match finished {
            1 => "A plan is finished".to_owned(),
            n => format!("{n} plans are finished"),
        };
        let stops = match stopped {
            1 => "Work stopped".to_owned(),
            n => format!("Work stopped in {n} projects"),
        };
        let asks = match requests {
            1 => "A request needs you".to_owned(),
            n => format!("{n} requests need you"),
        };
        let said = [
            (tasks.len(), needs),
            (requests, asks),
            (finished, ends),
            (stopped, stops),
        ];
        let mut said = said.into_iter().filter(|(n, _)| *n > 0).map(|(_, s)| s);
        Self {
            title: said.next().unwrap_or_default(),
            body: said.map(|s| s + ".").collect::<Vec<_>>().join(" "),
            place: place_of_all(news),
        }
    }
}

fn place_of(news: &News) -> String {
    match &news.what {
        Happened::NeedsYou {
            project_id,
            task_id,
            ..
        } => format!("/p/{project_id}/board?task={task_id}"),
        Happened::RequestNeedsYou {
            project_id,
            walk_id,
        } => format!("/p/{project_id}/request/{walk_id}"),
        Happened::Finished { project_id } => format!("/p/{project_id}/plan"),
        Happened::ChangeFinished { change_id } => {
            format!("/w/{}/changes/{change_id}", news.workspace_id)
        }
        Happened::Stopped { project_id } => format!("/p/{project_id}"),
    }
}

/// The place of the only one, or else the nearest that shows them all.
fn place_of_all(news: &[News]) -> String {
    let places: HashSet<String> = news.iter().map(place_of).collect();
    let workspaces: HashSet<&str> = news.iter().map(|n| n.workspace_id.as_str()).collect();
    match (places.len(), workspaces.iter().next()) {
        (1, _) => places.into_iter().next().unwrap_or_default(),
        (_, Some(id)) if workspaces.len() == 1 => format!("/w/{id}/live"),
        _ => "/workspaces".into(),
    }
}

/// What shows notifications. Its functions can wait for another program, for a few seconds at most.
pub trait Desktop: Send + Sync + 'static {
    /// Whether anything on this computer shows them.
    fn is_there(&self) -> bool;
    /// Shows one, or says why that is not possible.
    fn show(&self, note: &Note) -> Result<(), String>;
}

/// The desktop that all commands share.
#[derive(Clone)]
pub struct SharedDesktop(pub Arc<dyn Desktop>);

/// The user clicked on a notification.
struct Click {
    place: String,
    /// The desktop's permission to come to the front. Not every desktop gives one.
    token: Option<String>,
}

/// The desktop of this computer. A click opens the place of the notification in the window.
pub fn desktop_of(app: &AppHandle) -> SharedDesktop {
    #[cfg(target_os = "linux")]
    {
        let app = app.clone();
        let on_click = move |click: Click| {
            front::bring(&app, click.token);
            let event = OpenPlaceEvent { path: click.place };
            if let Err(e) = event.emit(&app) {
                tracing::warn!(error = %e, "failed to emit open:place");
            }
        };
        SharedDesktop(Arc::new(session_bus::SessionBus::new(on_click)))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        SharedDesktop(Arc::new(Nowhere))
    }
}

/// Stands for a system on which Lodestone cannot show notifications yet.
#[cfg(not(target_os = "linux"))]
struct Nowhere;

#[cfg(not(target_os = "linux"))]
impl Desktop for Nowhere {
    fn is_there(&self) -> bool {
        false
    }
    fn show(&self, _: &Note) -> Result<(), String> {
        Err("Lodestone cannot show notifications on this system yet.".into())
    }
}

/// Whether the user wants notifications. They do until they say no.
pub async fn is_on(store: &Store) -> StoreResult<bool> {
    Ok(store.get_setting(ON_KEY).await?.unwrap_or(true))
}

/// Keeps whether the user wants notifications.
pub async fn set_on(store: &Store, on: bool) -> StoreResult<()> {
    store.set_setting(ON_KEY, &on).await
}

/// Decides what is told, and when.
pub struct Notifier {
    store: Store,
    desktop: SharedDesktop,
    /// When the first of what is not told yet was seen.
    since: Option<Instant>,
}

impl Notifier {
    /// One that tells on this desktop what is new in the database.
    pub fn new(store: Store, desktop: SharedDesktop) -> Self {
        Self {
            store,
            desktop,
            since: None,
        }
    }

    /// Looks what is new, and tells it when enough time went by since the first of it. While the window is focused the
    /// user sees it there. That counts as told, and so does what happens while they want no notifications.
    pub async fn look(&mut self, now: Instant, is_focused: bool) -> StoreResult<()> {
        let all = news(&self.store).await?;
        let told: Option<HashSet<String>> = self.store.get_setting(TOLD_KEY).await?;
        // The very first time, everything is old.
        let is_quiet = is_focused || told.is_none() || !is_on(&self.store).await?;
        let is_new = |n: &&News| !told.as_ref().is_some_and(|t| t.contains(&n.id));
        let new: Vec<News> = all.iter().filter(is_new).cloned().collect();
        if !new.is_empty() && !is_quiet {
            let since = *self.since.get_or_insert(now);
            if now.duration_since(since) < GATHER {
                return Ok(());
            }
        }
        self.since = None;
        self.keep(&all, told.as_ref()).await?;
        if !new.is_empty() && !is_quiet {
            self.tell(Note::of(&new)).await;
        }
        Ok(())
    }

    /// Keeps that the user knows all this. What is over is forgotten: when it comes again, it has another id.
    async fn keep(&self, all: &[News], told: Option<&HashSet<String>>) -> StoreResult<()> {
        let ids: BTreeSet<&str> = all.iter().map(|n| n.id.as_str()).collect();
        let told: Option<BTreeSet<&str>> = told.map(|t| t.iter().map(String::as_str).collect());
        if told.as_ref() == Some(&ids) {
            return Ok(());
        }
        self.store.set_setting(TOLD_KEY, &ids).await
    }

    async fn tell(&self, note: Note) {
        if let Err(why) = show(&self.desktop, note).await {
            // The same is in the app.
            tracing::warn!(why, "a notification was not shown");
        }
    }
}

/// Shows a notification without holding up anything else.
pub async fn show(desktop: &SharedDesktop, note: Note) -> Result<(), String> {
    let desktop = desktop.clone();
    let shown = tauri::async_runtime::spawn_blocking(move || desktop.0.show(&note));
    shown.await.map_err(|e| e.to_string())?
}

/// Looks for news until the app ends.
pub fn follow(app: AppHandle, mut notifier: Notifier) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(LOOK_EVERY).await;
            let windows = app.webview_windows();
            let is_focused = windows.values().any(|w| w.is_focused().unwrap_or(false));
            if let Err(e) = notifier.look(Instant::now(), is_focused).await {
                tracing::warn!(error = %e, "could not look for news");
            }
        }
    });
}

#[cfg(test)]
mod tests;
