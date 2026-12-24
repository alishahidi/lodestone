//! Brings the window to the front.

use tauri::{AppHandle, Manager};

/// Shows the window over all others, also when it was minimized. `token` is what the desktop gave for that: Wayland lets
/// nobody come to the front without one.
#[cfg(target_os = "linux")]
pub(super) fn bring(app: &AppHandle, token: Option<String>) {
    use gtk::prelude::GtkWindowExt;
    let handle = app.clone();
    // Only that thread may touch a window.
    let asked = app.run_on_main_thread(move || {
        for window in handle.webview_windows().values() {
            let Ok(window) = window.gtk_window() else {
                continue;
            };
            if let Some(token) = &token {
                window.set_startup_id(token);
            }
            window.present();
        }
    });
    if let Err(e) = asked {
        tracing::warn!(error = %e, "the window did not come to the front");
    }
}
