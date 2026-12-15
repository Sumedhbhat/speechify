#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod dictation;
mod tray;
mod window;

use bridge::Bridge;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| window::show(app)))
        .manage(Bridge::default())
        .invoke_handler(tauri::generate_handler![bridge::replay])
        .on_window_event(window::hide_instead_of_closing)
        .setup(|app| {
            tray::install(app.handle())?;
            dictation::spawn(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Speechify could not start its window");
}
