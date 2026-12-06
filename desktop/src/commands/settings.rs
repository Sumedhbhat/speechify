use super::App;
use crate::shell;
use crate::worker::WorkerMessage;
use speechify_application::library::Settings;
use speechify_application::services::Bar;
use speechify_application::Result;
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub fn get_settings(shared: App) -> Settings {
    shared.library.settings()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, shared: App, settings: Settings) -> Result<()> {
    shared.library.save_settings(&settings, |enabled| {
        let launcher = app.autolaunch();
        let launch_result = if enabled { launcher.enable() } else { launcher.disable() };
        launch_result.map_err(|error| format!("Could not update launch at login: {error}"))
    })?;
    shared.rebind()?;
    shell::place_bar(&app, &Bar::Idle);
    shared.send(WorkerMessage::Reload);
    Ok(())
}

#[tauri::command]
pub fn pause_shortcuts(shared: App, paused: bool) {
    shared.pause_shortcuts(paused);
}
