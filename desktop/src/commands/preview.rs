use super::App;

#[tauri::command(async)]
pub fn try_format(shared: App, text: String, app: String) -> String {
    shared.library.try_format(&text, &app)
}
