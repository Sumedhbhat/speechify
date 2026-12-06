use speechify_application::Result;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn export_diagnostics(app: AppHandle) -> Result<String> {
    let log_dir = app
        .path()
        .app_log_dir()
        .map_err(|_| "Could not find the diagnostics folder.")?;
    let downloads = app
        .path()
        .download_dir()
        .map_err(|_| "Could not find your Downloads folder.")?;
    #[cfg(target_os = "macos")]
    let crash_dir = app
        .path()
        .home_dir()
        .ok()
        .map(|home| home.join("Library/Logs/DiagnosticReports"));
    #[cfg(not(target_os = "macos"))]
    let crash_dir: Option<std::path::PathBuf> = None;
    let path = crate::diagnostics::export(&log_dir, &downloads, crate::VERSION, crash_dir.as_deref())
        .map_err(|_| "Could not save diagnostics. Check that your Downloads folder is writable.")?;
    Ok(path.to_string_lossy().into_owned())
}
