use super::Keyboard;
use std::ffi::{c_char, c_int, c_ulong, c_void, CStr};
use std::ptr::NonNull;

pub(super) fn open() -> Option<DeviceState> {
    if crate::is_wayland() {
        None
    } else {
        DeviceState::checked_new()
    }
}

pub(super) fn refresh(_: &mut Keyboard) {}

pub(super) fn pressed(state: &DeviceState) -> Vec<String> {
    state.pressed()
}

// device_query 4.0.1's Linux query_keymap passes a pointer to a temporary
// array after its lifetime ends. Keep an owned buffer alive through XQueryKeymap
// instead. This connection is created, queried and closed on a single thread.
#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut c_void;
    fn XCloseDisplay(display: *mut c_void) -> c_int;
    fn XQueryKeymap(display: *mut c_void, keys: *mut c_char) -> c_int;
    fn XKeycodeToKeysym(display: *mut c_void, keycode: u8, index: c_int) -> c_ulong;
    fn XKeysymToString(symbol: c_ulong) -> *const c_char;
}

pub(super) struct DeviceState(NonNull<c_void>);

impl DeviceState {
    pub(super) fn checked_new() -> Option<Self> {
        NonNull::new(unsafe { XOpenDisplay(std::ptr::null()) }).map(Self)
    }

    pub(super) fn pressed(&self) -> Vec<String> {
        let mut keys = [0 as c_char; 32];
        unsafe { XQueryKeymap(self.0.as_ptr(), keys.as_mut_ptr()) };
        let mut names = Vec::new();
        for code in 8..=255_u8 {
            if keys[code as usize / 8] as u8 & (1 << (code % 8)) == 0 {
                continue;
            }
            let name = unsafe { XKeysymToString(XKeycodeToKeysym(self.0.as_ptr(), code, 0)) };
            names.push(if name.is_null() {
                "Other".into()
            } else {
                super::key_name(&unsafe { CStr::from_ptr(name) }.to_string_lossy())
            });
        }
        names
    }
}

impl Drop for DeviceState {
    fn drop(&mut self) {
        unsafe { XCloseDisplay(self.0.as_ptr()) };
    }
}
