use super::App;
use speechify_application::library::Rule;
use speechify_application::Result;

#[tauri::command]
pub fn rules(shared: App) -> Vec<Rule> {
    shared.library.rules()
}

#[tauri::command]
pub fn save_rules(shared: App, rules: Vec<Rule>) -> Result<()> {
    shared.library.save_rules(&rules)
}
