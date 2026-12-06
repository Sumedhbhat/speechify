#[cfg(not(any(windows, target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
use self::linux as platform;
#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(windows)]
use self::windows as platform;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    pub app: String,
    pub process: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editable {
    Yes,
    No,
    Unknown,
}

pub fn active_window() -> Option<Window> {
    let window = active_win_pos_rs::get_active_window().ok()?;
    let process = window
        .process_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(Window {
        app: window.app_name,
        process,
        title: window.title,
    })
}

/// Whether typing would land in a text field. This errs towards `Unknown`:
/// wrongly refusing to paste is worse than pasting into nothing.
pub fn editable() -> Editable {
    platform::editable()
}
