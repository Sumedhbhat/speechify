use super::App;
use serde::Serialize;
use speechify_application::models;
use std::sync::atomic::Ordering;

#[cfg(target_os = "windows")]
const PLATFORM: &str = "windows";
#[cfg(target_os = "macos")]
const PLATFORM: &str = "macos";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const PLATFORM: &str = "linux";

#[derive(Serialize)]
pub struct Status {
    version: String,
    platform: &'static str,
    wayland: bool,
    shortcuts: bool,
    updates: bool,
    speech_ready: bool,
    speech_device: String,
    speech_error: String,
    rewrite_reachable: bool,
    rewrite_models: Vec<String>,
    microphones: Vec<String>,
}

#[tauri::command(async)]
pub fn get_status(shared: App) -> Status {
    let speech = shared.speech.lock().map(|status| status.clone()).unwrap_or_default();
    let rewrite = models::rewrite_status(&shared.library.settings());
    Status {
        version: crate::VERSION.to_string(),
        platform: PLATFORM,
        wayland: speechify_os::is_wayland(),
        shortcuts: shared.keyboard_available.load(Ordering::Relaxed),
        updates: crate::updates::SUPPORTED,
        speech_ready: speech.ready,
        speech_device: speech.device,
        speech_error: speech.error,
        rewrite_reachable: rewrite.reachable,
        rewrite_models: rewrite.models,
        microphones: speechify_os::capture::microphones(),
    }
}
