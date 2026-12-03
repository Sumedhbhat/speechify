//! The commands the UI can call. Each mirrors a function in `packages/ui/src/shared/api.ts`.

use crate::shell;
use crate::worker::{Msg, Shared};
use serde::Serialize;
use speechify_application::app::Bar;
use speechify_application::history::{Dictation, Replacement};
use speechify_application::insights::Insights;
use speechify_application::library::{Note, Rule, Settings, Snippet, Suggestion, Word};
use speechify_application::models::{self, Progress, RewriteStatus, SpeechModel};
use speechify_application::pointer::Area;
use speechify_application::review::TeacherStatus;
use speechify_application::session::Event;
use speechify_application::Result;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

type App<'a> = State<'a, Arc<Shared>>;

#[tauri::command]
pub fn get_settings(shared: App) -> Settings {
    shared.library.settings()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, shared: App, settings: Settings) -> Result<()> {
    shared.library.save_settings(&settings, |enabled| {
        if cfg!(feature = "e2e") {
            return Ok(());
        }
        let launcher = app.autolaunch();
        let launch_result = if enabled { launcher.enable() } else { launcher.disable() };
        launch_result.map_err(|error| format!("Could not update launch at login: {error}"))
    })?;
    shared.rebind()?;
    shell::place_bar(&app, &Bar::Idle);
    shared.send(Msg::Reload);
    Ok(())
}

/// Settings is recording a shortcut: the keys pressed are for it.
#[tauri::command]
pub fn pause_shortcuts(shared: App, paused: bool) {
    shared.pause_shortcuts(paused);
}

#[derive(Serialize)]
pub struct Status {
    version: String,
    platform: &'static str,
    wayland: bool,
    /// Global shortcuts can be read: false on Wayland, or on a Mac where
    /// Speechify has not been allowed Accessibility access.
    shortcuts: bool,
    /// This build can update itself (macOS only).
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
        platform: if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "linux"
        },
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

/// A release newer than the running one.
#[derive(Serialize)]
pub struct Update {
    version: String,
    notes: String,
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Update>> {
    let found = crate::updates::find(&app).await?;
    Ok(found.map(|update| Update {
        version: update.version,
        notes: update.body.unwrap_or_default(),
    }))
}

/// Installs the newest release and restarts; returns only on failure.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<()> {
    crate::updates::install(&app).await
}

/// Asks only the language-model server; the Models page calls this as a
/// heartbeat, so it skips the rest of `get_status` (microphones and so on).
#[tauri::command(async)]
pub fn rewrite_status(shared: App) -> RewriteStatus {
    models::rewrite_status(&shared.library.settings())
}

#[tauri::command]
pub fn history(shared: App, search: String, limit: u32, offset: u32) -> Result<Vec<Dictation>> {
    shared.library.history(&search, limit, offset)
}

#[tauri::command]
pub fn edit_dictation(shared: App, id: i64, text: String) -> Result<Vec<Replacement>> {
    shared.library.edit_dictation(id, &text)
}

#[tauri::command]
pub fn delete_dictations(app: AppHandle, shared: App, ids: Option<Vec<i64>>) -> Result<()> {
    shared.library.delete_dictations(ids.as_deref())?;
    let _ = app.emit("history-changed", ());
    Ok(())
}

#[tauri::command]
pub fn flag_dictation(shared: App, id: i64, flagged: bool) -> Result<()> {
    shared.library.flag_dictation(id, flagged)
}

/// Base64 without a dependency: recordings are small.
fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n =
            (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[tauri::command(async)]
pub fn dictation_audio(shared: App, id: i64) -> Result<String> {
    Ok(shared
        .library
        .recording(id)?
        .map(|bytes| format!("data:audio/wav;base64,{}", base64(&bytes)))
        .unwrap_or_default())
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<()> {
    speechify_os::typing::copy(&text)
}

#[tauri::command]
pub fn get_insights(shared: App) -> Result<Insights> {
    shared.library.insights()
}

#[tauri::command]
pub fn dictionary(shared: App) -> Result<Vec<Word>> {
    shared.library.dictionary()
}

#[tauri::command]
pub fn add_word(shared: App, heard: String, term: String) -> Result<()> {
    shared.library.add_word(&heard, &term)
}

#[tauri::command]
pub fn remove_word(shared: App, id: i64) -> Result<()> {
    shared.library.remove_word(id)
}

#[tauri::command]
pub fn suggestions(shared: App) -> Result<Vec<Suggestion>> {
    shared.library.suggestions()
}

#[tauri::command]
pub fn resolve_suggestion(shared: App, id: i64, accept: bool) -> Result<()> {
    shared.library.resolve_suggestion(id, accept)
}

#[tauri::command]
pub fn snippets(shared: App) -> Result<Vec<Snippet>> {
    shared.library.snippets()
}

#[tauri::command]
pub fn save_snippet(shared: App, id: Option<i64>, trigger: String, expansion: String) -> Result<i64> {
    shared.library.save_snippet(id, &trigger, &expansion)
}

#[tauri::command]
pub fn delete_snippet(shared: App, id: i64) -> Result<()> {
    shared.library.delete_snippet(id)
}

#[tauri::command]
pub fn notes(shared: App) -> Result<Vec<Note>> {
    shared.library.notes()
}

#[tauri::command]
pub fn save_note(shared: App, id: Option<i64>, title: String, body: String) -> Result<i64> {
    shared.library.save_note(id, &title, &body)
}

#[tauri::command]
pub fn delete_note(shared: App, id: i64) -> Result<()> {
    shared.library.delete_note(id)
}

#[tauri::command]
pub fn rules(shared: App) -> Vec<Rule> {
    shared.library.rules()
}

#[tauri::command]
pub fn save_rules(shared: App, rules: Vec<Rule>) -> Result<()> {
    shared.library.save_rules(&rules)
}

#[tauri::command]
pub fn models(shared: App) -> Vec<SpeechModel> {
    shared.library.speech_models()
}

#[tauri::command]
pub fn download_model(app: AppHandle, shared: App, id: String) -> Result<()> {
    let Some(download) = shared.downloads.begin(&id)? else {
        return Ok(());
    };
    let shared = shared.inner().clone();
    std::thread::spawn(move || {
        download.run(&shared.library.models_dir(), |progress: Progress| {
            let _ = app.emit("model-progress", progress);
        });
        // The model the user is waiting for can load now.
        shared.send(Msg::Reload);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_download(shared: App, id: String) {
    shared.downloads.cancel(&id);
}

#[tauri::command]
pub fn delete_model(shared: App, id: String) -> Result<()> {
    shared.library.delete_model(&shared.downloads, &id)
}

#[tauri::command(async)]
pub fn pull_rewrite_model(app: AppHandle, shared: App, model: String) -> Result<()> {
    let pull = models::pull_rewrite_model(&shared.library.settings(), &model)?;
    std::thread::spawn(move || {
        pull.run(|progress| {
            let _ = app.emit("rewrite-progress", progress);
        });
    });
    Ok(())
}

#[tauri::command]
pub fn teacher_status(shared: App) -> TeacherStatus {
    shared
        .library
        .review_status(shared.teacher_running.load(Ordering::Relaxed))
}

#[tauri::command]
pub fn run_teacher(shared: App) {
    shared.send(Msg::Teacher);
}

#[tauri::command]
pub fn export_training(shared: App) -> Result<String> {
    Ok(shared.library.export_training()?.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn try_format(shared: App, text: String, app: String) -> String {
    shared.library.try_format(&text, &app)
}

#[tauri::command]
pub fn bar_action(app: AppHandle, shared: App, action: String) {
    match action.as_str() {
        "click" => shared.send(Msg::Input(Event::BarClick)),
        "cancel" => shared.send(Msg::Input(Event::BarCancel)),
        "undo" => shared.send(Msg::Input(Event::Undo)),
        _ => shell::show_bar(&app, &Bar::Idle),
    }
}

#[tauri::command]
pub fn bar_hit(app: AppHandle, rects: Vec<Area>) {
    if let Some(hit) = app.try_state::<shell::BarHit>() {
        hit.set(rects);
    }
}

#[tauri::command]
pub fn open_main(app: AppHandle, page: String) {
    shell::show_main(&app, &page);
}

/// A bounded support bundle saved locally, only when the user asks.
#[tauri::command]
pub fn export_diagnostics(app: AppHandle) -> Result<String> {
    let log_dir = crate::startup::log_dir(&app).map_err(|_| "Could not find the diagnostics folder.")?;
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
