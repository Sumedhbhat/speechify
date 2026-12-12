use super::App;
use speechify_application::library::Note;
use speechify_application::Result;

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
