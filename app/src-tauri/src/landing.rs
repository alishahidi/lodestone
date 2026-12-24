//! Brings work that waited for its branch into the user's folder, when they are back on it.

use std::time::Duration;

use lodestone_git::Git;
use lodestone_orchestrator::schedule::WorkEvent;
use tauri::{AppHandle, Manager};

use crate::commands::task::{announce, check_together_after};
use crate::error::AppResult;
use crate::state::AppState;

/// How often to look. Without work that waits, only the database is asked.
const LOOK: Duration = Duration::from_secs(5);

/// Looks for the whole life of the app.
pub fn follow(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(LOOK).await;
            if let Err(e) = land(&app).await {
                tracing::warn!(error = ?e, "work that waits did not come into the folder");
            }
        }
    });
}

async fn land(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    for project_id in state.store.projects_with_waiting_work().await? {
        let landed = state.work.land_waiting(&Git, state.data_dir(), &project_id);
        let landed = landed.await?;
        if let Some(last) = landed.last() {
            announce(app.clone(), project_id)(WorkEvent::Changed);
            check_together_after(app.clone(), &state, last);
        }
    }
    Ok(())
}
