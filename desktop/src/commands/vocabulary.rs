use super::App;
use speechify_application::library::{Snippet, Suggestion, Word};
use speechify_application::Result;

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
