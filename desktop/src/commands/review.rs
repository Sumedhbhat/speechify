use super::App;
use crate::worker::WorkerMessage;
use speechify_application::review::TeacherStatus;
use speechify_application::Result;
use std::sync::atomic::Ordering;

#[tauri::command]
pub fn teacher_status(shared: App) -> TeacherStatus {
    shared
        .library
        .review_status(shared.teacher_running.load(Ordering::Relaxed))
}

#[tauri::command]
pub fn run_teacher(shared: App) {
    shared.send(WorkerMessage::Teacher);
}

#[tauri::command]
pub fn export_training(shared: App) -> Result<String> {
    Ok(shared.library.export_training()?.to_string_lossy().into_owned())
}
