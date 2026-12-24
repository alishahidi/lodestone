//! Goes on with projects whose limit of the Claude plan is over.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::commands::task::{announce, task_loop};
use crate::error::AppResult;
use crate::state::AppState;

/// How often to look whether a limit is over.
const LOOK: Duration = Duration::from_secs(20);

/// Looks for the whole life of the app. The projects stand in the database, so closing Lodestone loses none.
pub fn follow(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(LOOK).await;
            if let Err(e) = go_on(&app).await {
                tracing::warn!(error = ?e, "work did not go on after a limit");
            }
        }
    });
}

async fn go_on(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    for id in state.work.over_limits(lodestone_store::now_ms()).await? {
        let begun = async {
            let tasks = task_loop(&state).await?;
            let tell = announce(app.clone(), id.clone());
            state.work.go_on(tasks, &id, None, tell).await?;
            AppResult::Ok(())
        };
        if let Err(e) = begun.await {
            let why = format!(
                "The limit of your Claude plan is over, but this did not go on. {}",
                e.message
            );
            state.work.stays_paused(&id, &why).await?;
        }
    }
    Ok(())
}
