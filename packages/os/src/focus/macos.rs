use super::Editable;
use std::ffi::{c_char, c_void, CStr};

type CFTypeRef = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(element: CFTypeRef, attribute: CFTypeRef, value: *mut CFTypeRef) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(allocator: CFTypeRef, text: *const c_char, encoding: u32) -> CFTypeRef;
    fn CFStringGetCString(string: CFTypeRef, buffer: *mut c_char, size: isize, encoding: u32) -> bool;
    fn CFGetTypeID(value: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFRelease(value: CFTypeRef);
}

const UTF8: u32 = 0x0800_0100;

/// Copies an accessibility attribute. The caller releases the result.
unsafe fn attribute(element: CFTypeRef, name: &CStr) -> Option<CFTypeRef> {
    let key = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8);
    if key.is_null() {
        return None;
    }
    let mut value: CFTypeRef = std::ptr::null();
    let status = AXUIElementCopyAttributeValue(element, key, &mut value);
    CFRelease(key);
    (status == 0 && !value.is_null()).then_some(value)
}

pub fn editable() -> Editable {
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return Editable::Unknown;
        }
        let focused = attribute(system, c"AXFocusedUIElement");
        CFRelease(system);
        let Some(focused) = focused else {
            return Editable::Unknown;
        };
        let role = attribute(focused, c"AXRole");
        CFRelease(focused);
        let Some(role) = role else {
            return Editable::Unknown;
        };
        let mut buffer = [0 as c_char; 128];
        let read = CFGetTypeID(role) == CFStringGetTypeID()
            && CFStringGetCString(role, buffer.as_mut_ptr(), buffer.len() as isize, UTF8);
        CFRelease(role);
        if !read {
            return Editable::Unknown;
        }
        match CStr::from_ptr(buffer.as_ptr()).to_string_lossy().as_ref() {
            "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField" => Editable::Yes,
            "AXButton" | "AXMenuItem" | "AXMenuBarItem" | "AXCheckBox" | "AXRadioButton" | "AXSlider" | "AXLink"
            | "AXToolbar" => Editable::No,
            // Web areas, groups and scroll areas may hold an editable region.
            _ => Editable::Unknown,
        }
    }
}
