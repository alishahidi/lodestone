//! Tauri shell for Lodestone. Thin: maps commands to orchestrator and store calls
//! and forwards events to the UI.

pub mod active_runs;
pub mod closing;
pub mod commands;
pub mod error;
pub mod events;
pub mod landing;
pub mod limits;
pub mod link_watch;
mod logging;
pub mod looks;
pub mod notifications;
pub mod open_with;
pub mod state;
pub mod updates;

use std::fs::{File, TryLockError};
use std::path::Path;
use std::sync::Mutex;

use lodestone_git::Git;
use lodestone_orchestrator::recover::recover;
use lodestone_store::{backup_daily, Store, StoreError, DB_FILE_NAME};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_specta::{collect_commands, collect_events, Builder};

use tracing_appender::non_blocking::WorkerGuard;

use crate::closing::Closing;
use crate::notifications::Notifier;
use crate::state::AppState;

/// Folder for backups inside the app data directory.
const BACKUPS_DIR: &str = "backups";
/// The file in the app data directory that is locked while Lodestone is open.
const LOCK_FILE: &str = "lodestone.lock";

/// Where debug builds write the TypeScript bindings (relative to `src-tauri`).
pub const BINDINGS_PATH: &str = "../ui/src/bindings.ts";

/// The typed command/event registry shared by the app and the bindings export.
pub fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::about::about_app,
            commands::health::health_check,
            commands::health::guard_check,
            commands::by_hand::link_open,
            commands::by_hand::own_sessions,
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
            commands::project::project_create_first,
            commands::project::project_update,
            commands::project::project_found_commands,
            commands::project::project_update_settings,
            commands::project::project_delete,
            commands::project::activity_list,
            commands::plan::plan_get,
            commands::plan::plan_size_request,
            commands::plan::plan_set_size,
            commands::plan::plan_ask_questions,
            commands::plan::plan_answer,
            commands::plan::plan_answer_own,
            commands::plan::plan_set_notes,
            commands::plan::plan_last_run,
            commands::plan::plan_cancel,
            commands::documents::plan_write_documents,
            commands::documents::plan_write_roadmap,
            commands::documents::plan_documents,
            commands::documents::plan_save_document,
            commands::documents::plan_document_versions,
            commands::research::research_documents,
            commands::research::research_save,
            commands::research::research_versions,
            commands::branches::branch_suggest,
            commands::branches::branch_name,
            commands::branches::branch_list,
            commands::branches::branch_news,
            commands::branches::branch_rename,
            commands::branches::branch_create,
            commands::branches::branch_move,
            commands::merges::branch_merge,
            commands::merges::git_get,
            commands::merges::merge_draft,
            commands::merges::merge_decide,
            commands::merges::merge_explain,
            commands::merges::merge_check,
            commands::merges::merge_finish,
            commands::merges::merge_drop,
            commands::merges::git_undo_merge,
            commands::detect::request_detect,
            commands::understand::request_understand,
            commands::understand::request_stop_reading,
            commands::docs::doc_list,
            commands::docs::doc_read,
            commands::docs::doc_save,
            commands::docs::doc_export,
            commands::docs::doc_print,
            commands::walks::walk_list,
            commands::walks::walk_open,
            commands::walks::walk_recent,
            commands::walks::walk_thread,
            commands::walks::walk_talk,
            commands::walks::walk_plan,
            commands::walks::walk_ends,
            commands::walks::walk_start,
            commands::walks::walk_go_on,
            commands::walks::walk_repeat,
            commands::walks::walk_stop,
            commands::walks::walk_leave_out,
            commands::walks::walk_skip_look,
            commands::walks::walk_use_here,
            commands::walks::walk_did_it,
            commands::walks::walk_bin,
            commands::walks::walk_put_back,
            commands::walks::walk_binned,
            commands::walks::walk_delete,
            commands::walks::walk_ask,
            commands::updates::updates_look,
            commands::updates::updates_set_on,
            commands::updates::updates_skip,
            commands::branches::branch_pull_draft,
            commands::branches::branch_pull_words,
            commands::branches::branch_pull,
            commands::branches::branch_pull_check,
            commands::branches::branch_delete,
            commands::code::code_files,
            commands::code::code_read,
            commands::code::code_save,
            commands::code::code_take_out,
            commands::code::code_put_back,
            commands::code::code_open,
            commands::code::code_change,
            commands::code::code_review,
            commands::code::code_stop,
            commands::code::git_history,
            commands::folder::git_now,
            commands::folder::git_look,
            commands::folder::git_commit,
            commands::folder::git_commit_words,
            commands::folder::git_undo_commit,
            commands::folder::git_push,
            commands::folder::git_target,
            commands::folder::git_facts,
            commands::folder::git_rules,
            commands::approval::plan_approve,
            commands::approval::plan_approved,
            commands::approval::plan_run_now,
            commands::approval::request_do,
            commands::task::project_trust_info,
            commands::task::project_trust,
            commands::look::project_look,
            commands::look::project_last_look,
            commands::look::project_stop_look,
            commands::task::project_start,
            commands::task::project_go_on,
            commands::task::project_pause,
            commands::task::project_stop,
            commands::task::task_retry,
            commands::task::task_message,
            commands::task::task_pause,
            commands::task::task_resume,
            commands::task::task_cancel,
            commands::task::work_all,
            commands::task::work_pause_all,
            commands::task::work_resume_all,
            commands::task::task_skip,
            commands::task::task_accept,
            commands::task::task_take_out,
            commands::task::task_put_back,
            commands::task::task_detail,
            commands::task::task_diff,
            commands::task::task_checkpoints,
            commands::task::task_go_back,
            commands::task::run_log,
            commands::task::run_packet,
            commands::task::permission_answer,
            commands::task::permission_rule,
            commands::task::permission_always,
            commands::task::work_now,
            commands::task::task_board,
            commands::task::task_times,
            commands::task::task_critical_path,
            commands::task::task_reorder,
            commands::edit_tasks::plan_save_roadmap,
            commands::edit_tasks::task_save,
            commands::edit_tasks::task_delete,
            commands::report::report_get,
            commands::budget::budget_today,
            commands::budget::budget_workspace,
            commands::budget::budget_project,
            commands::budget::budget_check,
            commands::budget::budget_set_limit,
            commands::budget::budget_set_rules,
            commands::edit::text_edit,
            commands::library::library_items,
            commands::library::library_create,
            commands::library::library_update,
            commands::library::library_override,
            commands::library::library_set_enabled,
            commands::library::library_delete,
            commands::library::library_order,
            commands::library::library_set_order,
            commands::library::library_projects,
            commands::library::library_file,
            commands::library::library_apply,
            commands::library::library_undo,
            commands::library::library_pull,
            commands::library::library_effective,
            commands::source::library_sources,
            commands::source::library_rules_above,
            commands::source::library_look_at,
            commands::source::library_take,
            commands::source::library_take_into_new,
            commands::source::library_remove_source,
            commands::source::library_pack_check,
            commands::source::library_pack_export,
            commands::inbox::inbox_list,
            commands::inbox::inbox_add,
            commands::inbox::inbox_wish,
            commands::attach::attach_list,
            commands::attach::attach_files,
            commands::attach::attach_picture,
            commands::attach::attach_remove,
            commands::attach::project_files_like,
            commands::inbox::inbox_read,
            commands::inbox::inbox_cancel,
            commands::inbox::inbox_delete,
            commands::inbox::inbox_open,
            commands::inbox::inbox_decide,
            commands::inbox::inbox_accept_all,
            commands::inbox::inbox_align,
            commands::inbox::inbox_edit,
            commands::inbox::inbox_projects,
            commands::inbox::inbox_file,
            commands::inbox::inbox_apply,
            commands::inbox::inbox_task_drafts,
            commands::inbox::inbox_delete_task_draft,
            commands::links::link_list,
            commands::links::link_create,
            commands::links::link_update,
            commands::links::link_delete,
            commands::links::link_found,
            commands::links::link_detect,
            commands::links::link_calls,
            commands::links::link_look,
            commands::links::link_keep,
            commands::links::link_dismiss,
            commands::changes::change_list,
            commands::changes::change_get,
            commands::changes::change_create,
            commands::changes::change_describe,
            commands::changes::change_plan,
            commands::changes::change_revise,
            commands::changes::change_edit_part,
            commands::changes::change_cancel,
            commands::changes::change_delete,
            commands::changes::change_approve,
            commands::changes::change_start,
            commands::changes::change_work,
            commands::changes::change_check_together,
            commands::changes::change_approve_work,
            commands::changes::change_roll_back,
            commands::changes::change_bring_back,
            commands::changes::change_check,
            commands::messages::message_list,
            commands::messages::message_dismiss,
            commands::messages::message_tell_again,
            commands::messages::message_send_now,
            commands::settings::settings_get_app,
            commands::settings::settings_set_theme,
            commands::settings::settings_set_go_on_after_limit,
            commands::by_hand::settings_set_open_with,
            commands::by_hand::folder_open,
            commands::by_hand::task_by_hand,
            commands::by_hand::task_give_back,
            commands::notification::notification_settings,
            commands::notification::notification_set,
            commands::notification::notification_try,
            commands::closing::close_shown,
            commands::closing::close_holds,
            commands::closing::close_work,
            commands::closing::close_answer,
        ])
        // Types the UI needs before any command returns them.
        .typ::<lodestone_domain::TaskStatus>()
        .typ::<lodestone_domain::Task>()
        .events(collect_events![
            events::RunOutputEvent,
            events::RunUsageEvent,
            events::PlanProgressEvent,
            events::InboxProgressEvent,
            events::ChangeProgressEvent,
            events::TaskProgressEvent,
            events::WorkChangedEvent,
            events::WalkChangedEvent,
            events::OpenPlaceEvent,
            events::CloseAskedEvent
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

/// Opens the database (with a copy first when an update changes it) and makes today's backup.
async fn open_store(data_dir: &Path) -> Result<Store, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    keep_private(data_dir);
    let backups = data_dir.join(BACKUPS_DIR);
    let store = Store::open_with_backup(&data_dir.join(DB_FILE_NAME), &backups)
        .await
        .map_err(|e| e.to_string())?;
    let today = jiff::ZonedDateTime::now().strftime("%Y-%m-%d").to_string();
    if let Err(e) = backup_daily(&store, &backups, &today).await {
        tracing::warn!(error = %e, "daily backup failed");
    }
    Ok(store)
}

/// Closes the folder for other people of this computer: plans, logs and copies are in it.
fn keep_private(data_dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let only_me = std::fs::Permissions::from_mode(0o700);
        if let Err(e) = std::fs::set_permissions(data_dir, only_me) {
            tracing::warn!(error = %e, "cannot close the data folder for others");
        }
    }
    #[cfg(not(unix))]
    let _ = data_dir;
}

/// Makes this the only Lodestone that works in `data_dir`, for as long as the result lives. A
/// second one would take the first one's work for left over, and clean it up.
fn claim(data_dir: &Path) -> Result<Option<File>, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let lock = File::create(data_dir.join(LOCK_FILE)).map_err(|e| e.to_string())?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Err("Lodestone is already open.".to_owned()),
        // Some network drives know no locks. That is no reason not to start.
        Err(TryLockError::Error(e)) => {
            tracing::warn!(error = %e, "cannot lock the data folder");
            Ok(None)
        }
    }
}

/// What the user reads when the database cannot be opened.
fn start_problem(data_dir: &Path, reason: &str) -> String {
    if reason == StoreError::Newer.to_string() {
        return format!(
            "{reason}\n\nThis is Lodestone {}. Nothing was changed. Install the newest version again to go on with your data.\n\n\
             The data: {}",
            env!("CARGO_PKG_VERSION"),
            data_dir.display(),
        );
    }
    format!(
        "Lodestone couldn't open its database.\n\n{reason}\n\nThe database: {}\nBackups: {}\n\n\
         To go back to a backup, move the database away and copy a backup to its place.",
        data_dir.join(DB_FILE_NAME).display(),
        data_dir.join(BACKUPS_DIR).display(),
    )
}

/// Says why Lodestone cannot start, and closes it after that.
fn refuse(app: &tauri::App, text: String) {
    tracing::error!(text, "cannot start");
    let handle = app.handle().clone();
    app.dialog()
        .message(text)
        .title("Lodestone can't start")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

/// Opens the database, puts right what the last time left behind, and opens the window. When
/// that is not possible, a message says why.
fn set_up(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = app.path().app_data_dir()?;
    app.manage(LogGuard(Mutex::new(logging::init(&data_dir))));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Lodestone starting");
    match claim(&data_dir) {
        Ok(lock) => app.manage(Claimed(lock)),
        Err(reason) => {
            refuse(app, reason);
            return Ok(());
        }
    };
    match tauri::async_runtime::block_on(open_store(&data_dir)) {
        Ok(store) => {
            // Before the window, so that nothing starts meanwhile.
            let recovery = recover(&store, &Git, &data_dir);
            if let Err(e) = tauri::async_runtime::block_on(recovery) {
                tracing::error!(error = %e, "could not put right what was left behind");
            }
            let desktop = notifications::desktop_of(app.handle());
            let notifier = Notifier::new(store.clone(), desktop.clone());
            app.manage(desktop);
            app.manage(Closing::default());
            app.manage(AppState::new(store, data_dir));
            notifications::follow(app.handle().clone(), notifier);
            limits::follow(app.handle().clone());
            link_watch::follow(app.handle().clone());
            landing::follow(app.handle().clone());
            commands::by_hand::follow(app.handle().clone());
            commands::by_hand::listen_for_own(app.handle());
            for window in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(app.handle(), window)?.build()?;
            }
        }
        Err(reason) => {
            refuse(app, start_problem(&data_dir, &reason));
        }
    }
    Ok(())
}

/// Holds the lock of [`claim`] until the app ends.
struct Claimed(#[allow(dead_code)] Option<File>);

/// Keeps the log writer alive; dropped on exit so the last lines are written.
struct LogGuard(Mutex<Option<WorkerGuard>>);

/// Ends every Claude Code run, then writes the last log lines.
fn clean_up(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        tauri::async_runtime::block_on(closing::stop_all(&state));
    }
    tracing::info!("Lodestone closed");
    if let Some(log) = app.try_state::<LogGuard>() {
        drop(log.0.lock().ok().and_then(|mut guard| guard.take()));
    }
}

/// Closes the app in order when the system or a terminal asks it to stop.
#[cfg(unix)]
fn exit_on_signals(app: AppHandle) {
    use tokio::signal::unix::{signal, SignalKind};
    tauri::async_runtime::spawn(async move {
        let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::hangup()),
        ) else {
            tracing::warn!("cannot listen for stop signals");
            return;
        };
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
            _ = hup.recv() => {}
        }
        app.exit(0);
    });
}

/// Builds and runs the Tauri application.
pub fn run() {
    let builder = specta_builder();

    #[cfg(debug_assertions)]
    if let Err(e) = export_bindings(Path::new(BINDINGS_PATH)) {
        eprintln!("Lodestone: failed to export TypeScript bindings: {e}");
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(builder.invoke_handler())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                closing::requested(window.app_handle(), api);
            }
        })
        .setup(move |app| {
            builder.mount_events(app)?;
            #[cfg(unix)]
            exit_on_signals(app.handle().clone());
            set_up(app)
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                clean_up(app);
            }
        }),
        Err(err) => {
            eprintln!("Lodestone failed to start: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_broken_database_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(DB_FILE_NAME), "not a database at all").unwrap();
        let reason = open_store(dir.path()).await.unwrap_err();
        let text = start_problem(dir.path(), &reason);
        assert!(text.contains("not a database"), "{text}");
        assert!(text.contains("backups"), "{text}");
    }

    #[tokio::test]
    async fn data_of_a_newer_lodestone_is_left_alone_and_explained() {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(dir.path()).await.unwrap();
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (99991231000000, 'from later', 1, x'00', 0)",
        )
        .execute(store.pool())
        .await
        .unwrap();
        // SQLite moves what waits in its log into the file, here and not at some moment after closing.
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(store.pool())
            .await
            .unwrap();
        store.close().await;
        std::fs::remove_dir_all(dir.path().join(BACKUPS_DIR)).unwrap();
        let file = dir.path().join(DB_FILE_NAME);
        let before = std::fs::read(&file).unwrap();

        let reason = open_store(dir.path()).await.unwrap_err();
        let text = start_problem(dir.path(), &reason);
        assert!(text.contains("newer version of Lodestone"), "{text}");
        assert!(text.contains("Nothing was changed"), "{text}");
        assert!(!text.contains("copy a backup"), "{text}");
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert!(!dir.path().join(BACKUPS_DIR).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn nobody_else_reads_the_data_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        open_store(&data).await.unwrap();
        let mode = std::fs::metadata(&data).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }

    #[test]
    fn only_one_lodestone_works_in_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let first = claim(&dir.path().join("new")).unwrap();
        let second = claim(&dir.path().join("new")).unwrap_err();
        assert!(second.contains("already open"), "{second}");
        drop(first);
        claim(&dir.path().join("new")).unwrap();
    }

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
