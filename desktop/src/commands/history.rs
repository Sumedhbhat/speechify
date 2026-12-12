use super::App;
use speechify_application::history::{Dictation, Replacement};
use speechify_application::Result;
use tauri::{AppHandle, Emitter};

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

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let packed_bytes =
            (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for character_index in 0..4 {
            if character_index <= chunk.len() {
                encoded.push(TABLE[(packed_bytes >> (18 - 6 * character_index) & 63) as usize] as char);
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

#[tauri::command(async)]
pub fn dictation_audio(shared: App, id: i64) -> Result<String> {
    Ok(shared
        .library
        .recording(id)?
        .map(|bytes| format!("data:audio/wav;base64,{}", encode_base64(&bytes)))
        .unwrap_or_default())
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<()> {
    speechify_os::typing::copy(&text)
}
