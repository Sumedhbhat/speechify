use tauri::{AppHandle, Manager};

pub fn bar_never_activates(app: &AppHandle) {
    use std::ffi::{c_char, c_void};
    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }
    let Some(window) = app.get_webview_window("bar") else {
        return;
    };
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(ns_window) = target.ns_window() else { return };
        unsafe {
            type Responds = unsafe extern "C" fn(*mut c_void, *const c_void, *const c_void) -> i8;
            type SetBool = unsafe extern "C" fn(*mut c_void, *const c_void, i8);
            let send = objc_msgSend as unsafe extern "C" fn();
            let responds = std::mem::transmute::<unsafe extern "C" fn(), Responds>(send);
            let set = std::mem::transmute::<unsafe extern "C" fn(), SetBool>(send);
            let check = sel_registerName(c"respondsToSelector:".as_ptr());
            let prevents = sel_registerName(c"_setPreventsActivation:".as_ptr());
            if responds(ns_window, check, prevents) != 0 {
                set(ns_window, prevents, 1);
            }
        }
    });
}
