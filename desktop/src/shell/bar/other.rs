pub(super) fn bar_visible(window: &tauri::WebviewWindow, visible: bool) {
    let _ = if visible { window.show() } else { window.hide() };
}

pub(super) fn bar_pass_through(window: &tauri::WebviewWindow, pass: bool) {
    let _ = window.set_ignore_cursor_events(pass);
}
