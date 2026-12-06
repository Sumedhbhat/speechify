use super::App;
use speechify_application::insights::Insights;
use speechify_application::Result;

#[tauri::command]
pub fn get_insights(shared: App) -> Result<Insights> {
    shared.library.insights()
}
