use std::path::{Path, PathBuf};
use tauri::AppHandle;

pub fn crash_dir(_: &AppHandle) -> Option<PathBuf> {
    None
}

pub(super) fn crash_summaries(_: Option<&Path>) -> Vec<serde_json::Value> {
    Vec::new()
}
