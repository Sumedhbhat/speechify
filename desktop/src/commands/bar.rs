use super::App;
use crate::shell;
use crate::worker::WorkerMessage;
use speechify_application::dictation::Event;
use speechify_application::pointer::Area;
use speechify_application::services::Bar;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn bar_action(app: AppHandle, shared: App, action: String) {
    match action.as_str() {
        "click" => shared.send(WorkerMessage::Input(Event::BarClick)),
        "cancel" => shared.send(WorkerMessage::Input(Event::BarCancel)),
        "undo" => shared.send(WorkerMessage::Input(Event::Undo)),
        _ => shell::show_bar(&app, &Bar::Idle),
    }
}

#[tauri::command]
pub fn bar_hit(app: AppHandle, rects: Vec<Area>) {
    if let Some(hit) = app.try_state::<shell::BarHit>() {
        hit.set(rects);
    }
}
