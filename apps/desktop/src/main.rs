#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod sidecar;
mod tray;
mod window;

use tauri::{AppHandle, RunEvent};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| window::show(app)))
        .invoke_handler(tauri::generate_handler![sidecar::send])
        .on_window_event(window::hide_main_instead_of_closing)
        .setup(|app| {
            tray::install(app.handle())?;
            sidecar::spawn(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Speechify could not start its window")
        .run(reopen_from_dock);
}

fn reopen_from_dock(app: &AppHandle, event: RunEvent) {
    #[cfg(target_os = "macos")]
    if let RunEvent::Reopen { .. } = event {
        window::show(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
