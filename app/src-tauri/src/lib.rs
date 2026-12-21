//! Tauri shell for Lodestone. Thin: maps commands to orchestrator and store calls.

/// Builds and runs the Tauri application.
pub fn run() {
    if let Err(err) = tauri::Builder::default().run(tauri::generate_context!()) {
        eprintln!("Lodestone failed to start: {err}");
        std::process::exit(1);
    }
}
