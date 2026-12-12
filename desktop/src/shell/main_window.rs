use tauri::{AppHandle, Emitter, Manager};

pub fn show_main(app: &AppHandle, page: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit_to("main", "navigate", page);
    }
}
