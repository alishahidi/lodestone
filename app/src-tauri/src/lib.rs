//! Tauri shell for Lodestone. Thin: maps commands to orchestrator and store calls
//! and forwards events to the UI.

pub mod commands;
pub mod error;
pub mod events;
mod logging;
pub mod state;

use std::path::Path;

use lodestone_store::{backup_daily, Store, DB_FILE_NAME};
use tauri::Manager;
use tauri_specta::{collect_commands, collect_events, Builder};

use crate::state::AppState;

/// Where debug builds write the TypeScript bindings (relative to `src-tauri`).
pub const BINDINGS_PATH: &str = "../ui/src/bindings.ts";

/// The typed command/event registry shared by the app and the bindings export.
pub fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::health::health_check,
            commands::health::settings_set_claude_path,
            commands::debug::debug_hello_run,
            commands::workspace::workspace_list,
            commands::workspace::workspace_get,
            commands::workspace::workspace_create,
            commands::workspace::workspace_update,
            commands::workspace::workspace_delete,
            commands::project::project_list,
            commands::project::project_get,
            commands::project::project_create,
            commands::project::project_update,
            commands::project::project_update_settings,
            commands::project::project_delete,
            commands::project::activity_list,
            commands::settings::settings_get_app,
            commands::settings::settings_set_theme,
        ])
        // Types the UI needs before any command returns them.
        .typ::<lodestone_domain::TaskStatus>()
        .typ::<lodestone_domain::Task>()
        .events(collect_events![
            events::RunOutputEvent,
            events::RunUsageEvent
        ])
        // Every i64 we send (token counts, millisecond timestamps) is far below 2^53.
        .dangerously_cast_bigints_to_number()
        // One TS type per Rust type (only Option optionality would differ).
        .disable_serde_phases()
}

/// Writes the TypeScript bindings to `path`.
pub fn export_bindings(path: &Path) -> Result<(), String> {
    specta_builder()
        .export(
            specta_typescript::Typescript::default().header("// @ts-nocheck\n/* eslint-disable */"),
            path,
        )
        .map_err(|e| e.to_string())
}

/// Opens the database, applies migrations and makes today's backup.
async fn open_store(data_dir: &Path) -> Result<Store, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let store = Store::open(&data_dir.join(DB_FILE_NAME))
        .await
        .map_err(|e| e.to_string())?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    if let Err(e) = backup_daily(&store, &data_dir.join("backups"), &today).await {
        tracing::warn!(error = %e, "daily backup failed");
    }
    Ok(store)
}

/// Builds and runs the Tauri application.
pub fn run() {
    let builder = specta_builder();

    #[cfg(debug_assertions)]
    if let Err(e) = export_bindings(Path::new(BINDINGS_PATH)) {
        eprintln!("Lodestone: failed to export TypeScript bindings: {e}");
    }

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app)?;
            let data_dir = app.path().app_data_dir()?;
            if let Some(guard) = logging::init(&data_dir) {
                app.manage(guard);
            }
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "Lodestone starting");
            let store = tauri::async_runtime::block_on(open_store(&data_dir))?;
            app.manage(AppState::new(store, data_dir));
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("Lodestone failed to start: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    /// Regenerates `app/ui/src/bindings.ts`. The file is committed; CI runs
    /// this test, so a stale file shows up as a diff.
    #[test]
    fn export_typescript_bindings() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(super::BINDINGS_PATH);
        super::export_bindings(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("healthCheck"));
        assert!(text.contains("run:output"));
    }
}
