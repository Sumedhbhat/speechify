use speechify_core::{Entry, Library, Settings, Term};
use tauri::{AppHandle, Runtime, State};

const HISTORY_SHOWN: usize = 200;

#[tauri::command]
pub async fn history(library: State<'_, Library>) -> Result<Vec<Entry>, String> {
    library.history(HISTORY_SHOWN).map_err(|error| error.to_string())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "Tauri passes managed state by value")]
pub fn settings(library: State<'_, Library>) -> Settings {
    library.settings()
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes managed state and arguments by value"
)]
pub fn set_settings<R: Runtime>(
    app: AppHandle<R>,
    library: State<'_, Library>,
    settings: Settings,
) -> Result<(), String> {
    let hide_bar = !settings.bar;
    library.set_settings(settings).map_err(|error| error.to_string())?;
    if hide_bar {
        crate::bar::set_visible(&app, false);
    }
    Ok(())
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "Tauri passes managed state by value")]
pub fn vocabulary(library: State<'_, Library>) -> Vec<Term> {
    library.vocabulary()
}

#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri passes managed state and arguments by value"
)]
pub fn set_vocabulary(library: State<'_, Library>, terms: Vec<Term>) -> Result<Vec<Term>, String> {
    library.set_vocabulary(&terms).map_err(|error| error.to_string())
}
