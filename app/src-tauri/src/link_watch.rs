//! Looks for links between projects by itself, so that a request knows what belongs to it before anybody opened Links. It
//! only reads files of this computer, and only again when a project came or its settings changed. What it finds stays a
//! suggestion.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lodestone_links::mark;
use tauri::{AppHandle, Manager};

use crate::commands::links::look_for_links;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// How often to look whether a project came. It only asks the database.
const LOOK: Duration = Duration::from_secs(20);
/// How often the files are asked whether they changed.
const FILES: Duration = Duration::from_secs(300);

/// What a workspace looked like when its links were last looked for.
#[derive(Debug)]
struct Seen {
    folders: Vec<String>,
    marks: Vec<u64>,
    at: Instant,
}

/// What every workspace looked like then, by its id.
#[derive(Debug, Default)]
pub struct Marks(HashMap<String, Seen>);

/// Looks for the whole life of the app.
pub fn follow(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut marks = Marks::default();
        loop {
            tokio::time::sleep(LOOK).await;
            let state = app.state::<AppState>();
            if let Err(e) = look_again(&state, &mut marks, FILES).await {
                tracing::warn!(error = %e.message, "links could not be looked for");
            }
        }
    });
}

/// Looks for links in each workspace whose projects are others than at the last time, or whose settings changed. `pause` is
/// how long the files of a workspace are left alone. Says how many workspaces were looked through.
pub async fn look_again(state: &AppState, marks: &mut Marks, pause: Duration) -> AppResult<usize> {
    let mut count = 0;
    let workspaces = state.store.list_workspaces().await?;
    marks
        .0
        .retain(|id, _| workspaces.iter().any(|w| w.id == *id));
    for workspace in workspaces {
        let projects = state.store.list_projects(&workspace.id).await?;
        let mut folders: Vec<_> = projects.into_iter().map(|p| p.root_path).collect();
        folders.sort();
        let last = marks.0.get(&workspace.id);
        let is_same = last.is_some_and(|l| l.folders == folders);
        // One project alone has nothing to depend on.
        if folders.len() < 2 || (is_same && last.is_some_and(|l| l.at.elapsed() < pause)) {
            continue;
        }
        let roots: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
        let read = tauri::async_runtime::spawn_blocking(move || {
            roots.iter().map(|root| mark(root)).collect::<Vec<_>>()
        });
        let now = read.await.map_err(|e| {
            AppError::new("internal", "The projects could not be read.").with_details(e.to_string())
        })?;
        let is_known = is_same && last.is_some_and(|l| l.marks == now);
        let seen = Seen {
            folders,
            marks: now,
            at: Instant::now(),
        };
        marks.0.insert(workspace.id.clone(), seen);
        if !is_known {
            look_for_links(state, &workspace.id).await?;
            count += 1;
        }
    }
    Ok(count)
}
