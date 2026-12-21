//! Logging: JSON lines in `<data_dir>/logs/lodestone.log.<date>`, one file per day.
//!
//! Info level never includes prompts or secrets; full prompts are logged at
//! debug level only.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

/// Installs the global subscriber. Keep the returned guard alive for the
/// lifetime of the app, or buffered lines are lost.
pub fn init(data_dir: &Path) -> Option<WorkerGuard> {
    let dir = data_dir.join("logs");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!(
            "Lodestone: cannot create log directory {}: {e}",
            dir.display()
        );
        return None;
    }
    let appender = tracing_appender::rolling::daily(&dir, "lodestone.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("LODESTONE_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn"));
    let file_layer = tracing_subscriber::fmt::layer()
        .json()
        .with_writer(writer)
        .with_ansi(false);
    let console = cfg!(debug_assertions).then(|| tracing_subscriber::fmt::layer().compact());
    let result = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(console)
        .try_init();
    if let Err(e) = result {
        eprintln!("Lodestone: logging already initialised: {e}");
    }
    Some(guard)
}
