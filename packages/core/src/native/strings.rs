use std::ffi::{c_char, CStr, CString};

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).expect("NUL bytes were replaced")
}

#[cfg_attr(feature = "fakes", allow(clippy::missing_safety_doc))]
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) unsafe fn read_c_string_lossy(pointer: *const c_char) -> String {
    if pointer.is_null() {
        String::new()
    } else {
        CStr::from_ptr(pointer).to_string_lossy().into_owned()
    }
}

#[cfg_attr(feature = "fakes", allow(clippy::missing_safety_doc))]
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) unsafe fn read_utf8_lossy(pointer: *const c_char, bytes: u64) -> String {
    if pointer.is_null() || bytes == 0 {
        return String::new();
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(pointer as *const u8, bytes as usize)).into_owned()
}
