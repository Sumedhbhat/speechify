use serde::Serialize;
use speechify_application::Result;
use tauri::AppHandle;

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

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<()> {
    crate::updates::install(&app).await
}
