#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bar;
mod bridge;
mod dictation;
mod insight;
mod library;
mod tray;
mod window;

use bridge::Bridge;
use tauri::{AppHandle, Manager, RunEvent};

const VERSION: &str = match option_env!("SPEECHIFY_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() {
    if std::env::args_os().any(|argument| argument == "--version") {
        println!("speechify {VERSION}");
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| window::show(app)))
        .manage(Bridge::default())
        .invoke_handler(tauri::generate_handler![
            bridge::replay,
            library::history,
            library::settings,
            library::set_settings,
            library::vocabulary,
            library::set_vocabulary
        ])
        .on_window_event(window::hide_main_instead_of_closing)
        .setup(|app| {
            tray::install(app.handle())?;
            bar::prepare(app.handle());
            let data = app.path().app_data_dir()?;
            let library = speechify_core::Library::open(&data).map_err(|error| error.to_string())?;
            insight::install(app.handle(), &data).map_err(|error| error.to_string())?;
            app.manage(library.clone());
            dictation::spawn(app.handle().clone(), library);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Speechify could not start its window")
        .run(|app, event| reopen_from_dock(app, &event));
}

fn reopen_from_dock(app: &AppHandle, event: &RunEvent) {
    #[cfg(target_os = "macos")]
    if let RunEvent::Reopen { .. } = event {
        window::show(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
