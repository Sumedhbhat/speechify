#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;

use speechify_app::{ThisComputer, show_window};
use tauri::{AppHandle, RunEvent};

const VERSION: &str = match option_env!("SPEECHIFY_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() {
    if std::env::args_os().any(|argument| argument == "--version") {
        println!("speechify {VERSION}");
        return;
    }
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)));
    speechify_app::app(builder, ThisComputer)
        .plugin(desktop::plugin())
        .build(speechify_app::context())
        .expect("Speechify could not start its window")
        .run(|app, event| reopen_from_dock(app, &event));
}

fn reopen_from_dock(app: &AppHandle, event: &RunEvent) {
    #[cfg(target_os = "macos")]
    if let RunEvent::Reopen { .. } = event {
        show_window(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
