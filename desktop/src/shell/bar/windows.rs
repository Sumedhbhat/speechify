use tauri::Manager;

// Tao clears its initial DONT_FOCUS marker after creation, so show() later
// uses SW_SHOW. Keep visibility native on Windows and explicitly avoid activation.
pub(super) fn bar_visible(window: &tauri::WebviewWindow, visible: bool) {
    let window = window.clone();
    let app = window.app_handle().clone();
    let _ = app.run_on_main_thread(move || {
        #[link(name = "user32")]
        extern "system" {
            fn ShowWindow(window: *mut std::ffi::c_void, command: i32) -> i32;
        }
        const SW_SHOWNOACTIVATE: i32 = 4;
        const SW_HIDE: i32 = 0;
        if let Ok(handle) = window.hwnd() {
            unsafe {
                ShowWindow(handle.0, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    });
}

pub(super) fn bar_pass_through(window: &tauri::WebviewWindow, pass: bool) {
    let window = window.clone();
    let app = window.app_handle().clone();
    let _ = app.run_on_main_thread(move || {
        #[link(name = "user32")]
        extern "system" {
            fn GetWindowLongPtrW(window: *mut std::ffi::c_void, index: i32) -> isize;
            fn SetWindowLongPtrW(window: *mut std::ffi::c_void, index: i32, value: isize) -> isize;
        }
        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TRANSPARENT: isize = 0x20;
        const WS_EX_LAYERED: isize = 0x80000;
        const BITS: isize = WS_EX_TRANSPARENT | WS_EX_LAYERED;
        if let Ok(handle) = window.hwnd() {
            unsafe {
                let style = GetWindowLongPtrW(handle.0, GWL_EXSTYLE);
                let style = if pass { style | BITS } else { style & !BITS };
                SetWindowLongPtrW(handle.0, GWL_EXSTYLE, style);
            }
        }
    });
}
