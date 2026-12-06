use super::App;
use crate::worker::WorkerMessage;
use speechify_application::models::{self, Progress, RewriteStatus, SpeechModel};
use speechify_application::Result;
use tauri::{AppHandle, Emitter};

/// Asks only the language-model server; the Models page calls this as a
/// heartbeat, so it skips the rest of `get_status` (microphones and so on).
#[tauri::command(async)]
pub fn rewrite_status(shared: App) -> RewriteStatus {
    models::rewrite_status(&shared.library.settings())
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
        shared.send(WorkerMessage::Reload);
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
